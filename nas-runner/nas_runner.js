// nas-runner/nas_runner.js

(async () => {
    //
    // NAS-Runner: A script for JS-Slash-Runner to integrate NAS state management.
    // This script is bundled with its WASM module and hooks into TavernAI events
    // to process NAS commands within messages.
    //

    console.log('[NAS-Runner] Initializing...');

    let execute_nas;
    let nasSchemas = {}; // Will hold the pre-defined schemas from lorebooks, under the '__nas__' key.

    // --- 1. Initialize WASM Module ---
    try {
        await window.init(); // Explicitly call the function on the window object
        execute_nas = window.execute_nas;
        if (typeof execute_nas !== 'function') {
            throw new Error("execute_nas not found on window object after init.");
        }
        console.log('[NAS-Runner] WASM module initialized successfully.');
    } catch (error) {
        console.error('[NAS-Runner] Failed to initialize the WASM module:', error);
        toastr.error('Failed to initialize NAS WASM module. Check console for details.', 'NAS Runner Error');
        return;
    }

    // --- 2. Event Listener Registration ---
    // Hook into the message receiving event provided by JS-Slash-Runner.
    // This allows us to inspect every new message for NAS commands.
    // if (typeof eventOn === 'undefined' || typeof tavern_events === 'undefined') {
    //     console.error('[NAS-Runner] JS-Slash-Runner API not found. Script cannot function.');
    //     toastr.error('JS-Slash-Runner API not available.', 'NAS Runner Error');
    //     return;
    // }

    // --- 3. Initialization Logic for [NAS_InitVar] (Mimicking MagVarUpdate) ---
    const initializeNasState = async () => {
        console.log('[NAS-Runner] Initializing schemas from [NAS_InitVar] lorebooks...');
        let initScript = '';
        try {
            // This logic is a direct adaptation of MagVarUpdate's lorebook discovery.
            const lorebook_settings = await getLorebookSettings();
            const enabled_lorebook_list = [...lorebook_settings.selected_global_lorebooks];
            const char_lorebook = await getCurrentCharPrimaryLorebook();
            if (char_lorebook) {
                enabled_lorebook_list.push(char_lorebook);
            }
            
            const uniqueBookNames = [...new Set(enabled_lorebook_list)];
            console.log('[NAS-Runner] Active lorebooks:', uniqueBookNames);

            for (const bookName of uniqueBookNames) {
                const entries = await getLorebookEntries(bookName);
                for (const entry of entries) {
                    // MagVarUpdate uses entry.comment, so we will too.
                    if (entry.comment?.toLowerCase().includes('[nas_initvar]')) {
                        console.log(`[NAS-Runner] Found [NAS_InitVar] in lorebook '${bookName}', entry: ${entry.comment}`);
                        initScript += entry.content + '\n';
                    }
                }
            }

            if (initScript) {
                const resultJson = execute_nas(initScript, JSON.stringify({ root: {} }));
                const result = JSON.parse(resultJson);
                if (result.error) {
                    throw new Error(`Schema initialization failed: ${JSON.stringify(result.error)}`);
                }
                nasSchemas = result.final_state?.__nas__ || {};
                console.log('[NAS-Runner] Successfully initialized schemas:', nasSchemas);
                toastr.success('NAS schemas initialized from lorebooks.', 'NAS Runner');
            } else {
                console.log('[NAS-Runner] No [NAS_InitVar] entries found in active lorebooks.');
                nasSchemas = {};
            }
        } catch (error) {
            console.error('[NAS-Runner] Error during [NAS_InitVar] initialization:', error);
            toastr.error('Error initializing NAS schemas from lorebooks.', 'NAS Runner Error');
            nasSchemas = {};
        }
    };


    // --- 4. State Management Logic ---

    /**
     * Finds the most recent valid NAS state by traversing backwards from the given message ID.
     * @param {number} start_message_id The message ID to start searching from.
     * @returns {Promise<object>} The most recent state object, or an empty object if none is found.
     */
    const getLastValidNasState = async (start_message_id) => {
        for (let i = start_message_id; i >= 0; i--) {
            const message = getChatMessages(i, { include_swipes: false }).at(-1);
            if (message?.data?.__nas_state__) {
                console.log(`[NAS-Runner] Found last valid state at message_id: ${i}`);
                return message.data.__nas_state__;
            }
        }
        console.log('[NAS-Runner] No prior valid state found. Starting fresh.');
        return {};
    };

    // --- 5. Message Handling Logic ---
    const handleNasInMessage = async (message_id) => {
        if (!execute_nas) return;

        const chat_message = getChatMessages(message_id, { include_swipes: false }).at(-1);
        if (!chat_message) return;

        // Clear the volatile debug variables for every new message.
        await updateVariablesWith(existingChatVars => {
            const newChatVars = existingChatVars || {};
            let changed = false;
            if (newChatVars.nas_error) { newChatVars.nas_error = null; changed = true; }
            if (newChatVars.nas_delta_output) { newChatVars.nas_delta_output = null; changed = true; }
            return changed ? newChatVars : null;
        }, { type: 'chat' });

        const nasRegex = /```nas\n([\s\S]+?)\n```/g;
        const scripts = [];
        let match;
        while ((match = nasRegex.exec(chat_message.message)) !== null) {
            scripts.push(match[1]);
        }

        if (scripts.length > 0) {
            const fullScript = scripts.join('\n\n');
            console.log('[NAS-Runner] Detected NAS script in message_id:', message_id);

            try {
                // The one true source of state is the chain of messages.
                const lastState = await getLastValidNasState(message_id - 1);

                // Combine the narrative state with the initial schemas from lorebooks.
                const currentState = {
                    ...lastState,
                    __nas__: {
                        ...(lastState.__nas__ || {}), // Preserve schemas from previous runs
                        schemas: {
                            ...(lastState.__nas__?.schemas || {}),
                            ...(nasSchemas.schemas || {}), // Lorebook schemas can override
                        }
                    },
                };
                const currentStateJson = JSON.stringify({ root: currentState });

                console.log('[NAS-Runner] Executing with state:', currentStateJson);
                const result_json = execute_nas(fullScript, currentStateJson);
                const result = JSON.parse(result_json);

                // Update the chat variables.
                await updateVariablesWith(existingChatVars => {
                    const newChatVars = existingChatVars || {};
                    
                    // nas_output is the LLM's "memory". It must always be a valid state.
                    if (result.final_state && result.formatted_state) {
                        // On success, the memory is the new, formatted state.
                        newChatVars.nas_output = result.formatted_state;
                    } else {
                        // On error, the memory reverts to the last known good state.
                        // We stringify the raw lastState object as a fallback.
                        newChatVars.nas_output = JSON.stringify({ root: lastState }, null, 2);
                    }

                    // The volatile variables show the outcome of the *current* run.
                    newChatVars.nas_error = result.error || null;
                    newChatVars.nas_delta_output = result.diff || null;
                    return newChatVars;
                }, { type: 'chat' });
                console.log('[NAS-Runner] Chat variables updated.');

                // Always update the message data to ensure the state chain is never broken.
                await updateVariablesWith(existingMsgVars => {
                    const newVars = existingMsgVars || {};
                    if (result.final_state) {
                        // On success, save the new state.
                        newVars.__nas_state__ = result.final_state;
                    } else {
                        // On error, save the state *before* this script was run.
                        // This makes the current message a "failed transaction" that
                        // still carries forward the last known good state.
                        newVars.__nas_state__ = lastState;
                    }
                    // Also attach the error and diff to the message for inspection.
                    newVars.nas_error = result.error || null;
                    newVars.nas_delta_output = result.diff || null;
                    return newVars;
                }, { type: 'message', message_id: message_id });

                if (result.final_state) {
                    console.log('[NAS-Runner] Narrative state updated on message:', message_id);
                    toastr.success('NAS script executed successfully.', 'NAS Runner');
                } else if (result.error) {
                    console.error('[NAS-Runner] Execution error:', result.error);
                    toastr.warning('NAS script executed with errors. See message data and chat variables for details.', 'NAS Runner');
                }
            } catch (e) {
                console.error('[NAS-Runner] Critical error during WASM execution:', e);
                toastr.error('A critical error occurred in the NAS WASM module.', 'NAS Runner Error');
            }
        }
    };

    eventOn(tavern_events.MESSAGE_RECEIVED, handleNasInMessage);
    // Re-initialize schemas when a new generation starts, as lorebooks might have changed.
    eventOn(tavern_events.GENERATION_STARTED, initializeNasState);

    // Run initialization once on script load.
    await initializeNasState();

    console.log('[NAS-Runner] Event listeners registered. Ready to process messages.');
    toastr.success('NAS Runner is active and initialized.', 'NAS Runner');

})();