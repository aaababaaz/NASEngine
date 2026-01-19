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

    // --- 3. Initialization Logic for [NAS_InitVar] (Mimicking MagVarUpdate) ---
    const initializeNasState = async () => {
        console.log('[NAS-Runner] Initializing schemas from [NAS_InitVar] lorebooks...');
        let initScript = '';
        try {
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
                    if (entry.comment?.toLowerCase().includes('[nas_initvar]')) {
                        console.log(`[NAS-Runner] Found [NAS_InitVar] in lorebook '${bookName}', entry: ${entry.comment}`);
                        initScript += entry.content + '\n';
                    }
                }
            }

            if (initScript) {
                // FIX: Pass empty object directly, do not wrap in { root: {} }
                const resultJson = execute_nas(initScript, JSON.stringify({}));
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
                const lastState = await getLastValidNasState(message_id - 1);

                const currentState = {
                    ...lastState,
                    __nas__: {
                        ...(lastState.__nas__ || {}),
                        schemas: {
                            ...(lastState.__nas__?.schemas || {}),
                            ...(nasSchemas.schemas || {}),
                        }
                    },
                };

                // FIX: Do NOT wrap in { root: currentState }. Pass currentState directly.
                // The Rust engine expects the raw state object.
                const currentStateJson = JSON.stringify(currentState);

                console.log('[NAS-Runner] Executing with state:', currentStateJson);
                const result_json = execute_nas(fullScript, currentStateJson);
                const result = JSON.parse(result_json);

                await updateVariablesWith(existingChatVars => {
                    const newChatVars = existingChatVars || {};

                    if (result.final_state && result.formatted_state) {
                        newChatVars.nas_output = result.formatted_state;
                    } else {
                        newChatVars.nas_output = JSON.stringify(lastState, null, 2);
                    }

                    newChatVars.nas_error = result.error || null;
                    newChatVars.nas_delta_output = result.diff || null;
                    newChatVars.nas_report = result.report || null;
                    return newChatVars;
                }, { type: 'chat' });
                console.log('[NAS-Runner] Chat variables updated.');

                await updateVariablesWith(existingMsgVars => {
                    const newVars = existingMsgVars || {};
                    if (result.final_state) {
                        newVars.__nas_state__ = result.final_state;
                    } else {
                        newVars.__nas_state__ = lastState;
                    }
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
    eventOn(tavern_events.GENERATION_STARTED, initializeNasState);

    await initializeNasState();

    console.log('[NAS-Runner] Event listeners registered. Ready to process messages.');
    toastr.success('NAS Runner is active and initialized.', 'NAS Runner');

})();
        