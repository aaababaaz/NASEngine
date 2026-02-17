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
    let schemaInitPromise = null;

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

    // --- 2. State Helper (Backtracking) ---
    const getLastValidNasState = async (start_message_id) => {
        // [Logic Fix] Handle undefined start_message_id for rollback context
        if (start_message_id === undefined || start_message_id === null) {
            const last = getChatMessages(-1, { include_swipes: false }).at(-1);
            if (!last) return {};
            start_message_id = last.message_id;
        }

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

    const getLastExecutedNasSnapshot = async (start_message_id) => {
        // Find the last message that actually executed NAS (not just state propagation).
        if (start_message_id === undefined || start_message_id === null) {
            const last = getChatMessages(-1, { include_swipes: false }).at(-1);
            if (!last) {
                return {
                    message_id: null,
                    state: {},
                    formatted_state: null,
                    engine: null,
                    error: null,
                    delta: null,
                    report: null,
                };
            }
            start_message_id = last.message_id;
        }

        for (let i = start_message_id; i >= 0; i--) {
            const message = getChatMessages(i, { include_swipes: false }).at(-1);
            const data = message?.data;
            if (!data?.__nas_state__) continue;

            // A message is considered an "executed snapshot" only if it carries execution metadata.
            // (Messages without scripts only get __nas_state__ propagated forward.)
            const hasMeta =
                data &&
                (Object.prototype.hasOwnProperty.call(data, "nas_delta_output") ||
                    Object.prototype.hasOwnProperty.call(data, "nas_error") ||
                    Object.prototype.hasOwnProperty.call(data, "nas_report") ||
                    Object.prototype.hasOwnProperty.call(data, "nas_engine") ||
                    Object.prototype.hasOwnProperty.call(data, "nas_output"));

            if (!hasMeta) continue;

            console.log(`[NAS-Runner] Found last executed snapshot at message_id: ${i}`);
            return {
                message_id: i,
                state: data.__nas_state__,
                formatted_state: data.nas_output ?? null,
                engine: data.nas_engine ?? null,
                error: data.nas_error ?? null,
                delta: data.nas_delta_output ?? null,
                report: data.nas_report ?? null,
            };
        }

        console.log('[NAS-Runner] No prior executed snapshot found. Starting fresh.');
        return {
            message_id: null,
            state: {},
            formatted_state: null,
            engine: null,
            error: null,
            delta: null,
            report: null,
        };
    };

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

    const ensureSchemasReady = async () => {
        if (!schemaInitPromise) return;
        try {
            await schemaInitPromise;
        } finally {
            schemaInitPromise = null;
        }
    };

    const kickSchemaInit = () => {
        // Avoid stacking multiple concurrent initializations; keep the latest promise.
        if (!schemaInitPromise) {
            schemaInitPromise = initializeNasState();
        }
        return schemaInitPromise;
    };

    // --- 4. Event: Generation Started (FIX FOR SWIPES) ---
    const onGenerationStarted = async () => {
        // NOTE: This handler is intentionally idempotent and may run more than once per generation
        // (e.g. on GENERATE_BEFORE_COMBINE_PROMPTS and again on GENERATION_STARTED).
        // Only prompt-time variables are rolled back here; message state is updated when
        // MESSAGE_SWIPED / MESSAGE_RECEIVED / MESSAGE_SENT fire.

        // Identify the anchor message (the last one in current chat)
        const last = getChatMessages(-1, { include_swipes: false }).at(-1);
        const lastMsgIndex = last?.message_id ?? -1;

        // If the last message is an assistant message, Generation Started is usually a swipe/regeneration
        // that will overwrite that message. In that case, roll back to the state *before* this message.
        const rollbackAnchor = last?.role === 'assistant' ? lastMsgIndex - 1 : lastMsgIndex;

        console.log(
            `[NAS-Runner] Generation Started. Rolling back context to state of msg #${rollbackAnchor} (last=${lastMsgIndex}, role=${last?.role ?? 'unknown'})`
        );

        // Rollback prompt-time variables to the last executed NAS snapshot <= rollbackAnchor.
        const snap = await getLastExecutedNasSnapshot(rollbackAnchor);

        // Update Chat Variables to reset context for the LLM
        await updateVariablesWith(vars => {
            const v = vars || {};
            const cleanState = snap.state ?? {};

            // Restore persistent memory (State)
            v.nas_output =
                typeof snap.formatted_state === 'string' && snap.formatted_state.length > 0
                    ? snap.formatted_state
                    : (cleanState && Object.keys(cleanState).length > 0)
                        ? JSON.stringify(cleanState, null, 2)
                        : "{}";

            // Expose reserved/meta namespace separately from `nas_output` (which intentionally hides `__nas__`).
            v.nas_meta_info = (cleanState && typeof cleanState === 'object' && cleanState.__nas__)
                ? cleanState.__nas__
                : null;

            // Restore volatiles to the snapshot (not null), so prompt stays consistent and avoids "future info".
            v.nas_engine = snap.engine ?? null;
            v.nas_error = snap.error ?? null;
            v.nas_delta_output = snap.delta ?? null;
            v.nas_report = snap.report ?? null;

            return v;
        }, { type: 'chat' });

        console.log(
            `[NAS-Runner] Chat variables rolled back to executed snapshot msg #${snap.message_id ?? 'none'} (anchor=${rollbackAnchor}).`
        );

        // Re-run schema initialization in the background (do not block rollback).
        // The next NAS execution will await this via ensureSchemasReady().
        kickSchemaInit();
    };

    const extractNasScripts = (message) => {
        if (typeof message !== 'string' || message.length === 0) return [];

        const updateVarRegex = /<UpdateVariable\b[^>]*>([\s\S]*?)<\/UpdateVariable>/gi;
        const nasRegex = /```nas\s+([\s\S]+?)\s*```/gi;

        // Preferred: only execute ```nas fences inside <UpdateVariable> blocks.
        // This allows models to "draft" NAS in other parts (e.g., thinking) without triggering execution.
        const updateVarBlocks = [];
        let updateMatch;
        while ((updateMatch = updateVarRegex.exec(message)) !== null) {
            updateVarBlocks.push(updateMatch[1]);
        }

        const scripts = [];
        if (updateVarBlocks.length > 0) {
            for (const block of updateVarBlocks) {
                nasRegex.lastIndex = 0;
                let match;
                while ((match = nasRegex.exec(block)) !== null) {
                    scripts.push(match[1]);
                }
            }
            return scripts;
        }

        // Fallback: when there is no <UpdateVariable> wrapper, only execute the LAST ```nas fence.
        // This reduces accidental execution when earlier fences are used for drafts/analysis.
        let last = null;
        let match;
        const allFences = new RegExp(nasRegex.source, nasRegex.flags);
        while ((match = allFences.exec(message)) !== null) {
            last = match[1];
        }
        return last ? [last] : [];
    };

    // --- 5. Message Handling Logic ---
    const handleNasInMessage = async (message_id) => {
        if (!execute_nas) return;

        await ensureSchemasReady();

        const chat_message = getChatMessages(message_id, { include_swipes: false }).at(-1);
        if (!chat_message) return;

        const scripts = extractNasScripts(chat_message.message);

        const lastState = await getLastValidNasState(message_id - 1);

        if (scripts.length > 0) {
            // [Fix] Clear volatile variables for the current run start.
            // This ensures that when a new script runs, we don't see old errors.
            await updateVariablesWith(existingChatVars => {
                const newChatVars = existingChatVars || {};
                newChatVars.nas_error = null;
                newChatVars.nas_delta_output = null;
                newChatVars.nas_report = null;
                return newChatVars;
            }, { type: 'chat' });

            const fullScript = scripts.join('\n\n');
            console.log('[NAS-Runner] Detected NAS script in message_id:', message_id);

            try {
                const currentState = {
                    ...lastState,
                    __nas__: {
                        ...(lastState.__nas__ || {}), // Preserve schemas from previous runs
                        // [Fix] Singular 'schema' to match engine spec
                        schema: {
                            ...(lastState.__nas__?.schema || {}),
                            ...(nasSchemas.schema || {}),
                        }
                    },
                };

                // FIX: Pass empty object directly, do not wrap in { root: {} }
                const currentStateJson = JSON.stringify(currentState);

                console.log('[NAS-Runner] Executing with state:', currentStateJson);
                const result_json = execute_nas(fullScript, currentStateJson);
                const result = JSON.parse(result_json);
                if (result.engine) {
                    console.log('[NAS-Runner] Engine:', result.engine);
                }

                await updateVariablesWith(existingChatVars => {
                    const newChatVars = existingChatVars || {};

                    if (result.final_state && typeof result.formatted_state === 'string') {
                        newChatVars.nas_output = result.formatted_state;
                    } else {
                        newChatVars.nas_output = JSON.stringify(lastState, null, 2);
                    }

                    // Expose reserved/meta namespace separately from `nas_output` (which intentionally hides `__nas__`).
                    newChatVars.nas_meta_info =
                        result.final_state && typeof result.final_state === 'object'
                            ? (result.final_state.__nas__ ?? null)
                            : null;

                    newChatVars.nas_engine = result.engine || null;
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
                    newVars.nas_output = typeof result.formatted_state === 'string' ? result.formatted_state : null;
                    newVars.nas_engine = result.engine || null;
                    newVars.nas_error = result.error || null;
                    newVars.nas_delta_output = result.diff || null;
                    newVars.nas_report = result.report || null;
                    newVars.nas_meta_info =
                        result.final_state && typeof result.final_state === 'object'
                            ? (result.final_state.__nas__ ?? null)
                            : null;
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
        } else {
            // Propagate state forward if no script.
            // Important: this must overwrite existing __nas_state__ to avoid stale chains after edits/swipes.
            await updateVariablesWith(existingMsgVars => {
                const newVars = existingMsgVars || {};

                newVars.__nas_state__ = lastState;

                // Messages without NAS fences should not look like "executed snapshots".
                // Clear any stale execution metadata left over from previous content.
                delete newVars.nas_output;
                delete newVars.nas_engine;
                delete newVars.nas_error;
                delete newVars.nas_delta_output;
                delete newVars.nas_report;
                delete newVars.nas_meta_info;

                console.log('[NAS-Runner] Propagating state forward (no script).');
                return newVars;
            }, { type: 'message', message_id: message_id });
        }
    };

    const replayFromMessage = async (start_message_id) => {
        const last = getChatMessages(-1, { include_swipes: false }).at(-1);
        const lastMsgIndex = last?.message_id ?? -1;
        if (lastMsgIndex < 0) return;

        const start = Math.max(0, Number(start_message_id));
        for (let i = start; i <= lastMsgIndex; i++) {
            await handleNasInMessage(i);
        }
    };

    // JS-Slash-Runner emits MESSAGE_SENT for user-role inserts, MESSAGE_RECEIVED for assistant-role inserts.
    // Register all relevant message events so NAS works regardless of role and supports edits/swipes.
    if (tavern_events.MESSAGE_SENT) eventOn(tavern_events.MESSAGE_SENT, handleNasInMessage);
    if (tavern_events.MESSAGE_RECEIVED) eventOn(tavern_events.MESSAGE_RECEIVED, handleNasInMessage);
    // Swipes/edits mutate prior message content; replay forward to keep message state chains consistent.
    if (tavern_events.MESSAGE_SWIPED) eventOn(tavern_events.MESSAGE_SWIPED, replayFromMessage);
    if (tavern_events.MESSAGE_EDITED) eventOn(tavern_events.MESSAGE_EDITED, replayFromMessage);
    // [Fix] Ensure prompt-time rollback happens early (before prompts are combined),
    // and also keep GENERATION_STARTED as a safety net for differing SillyTavern flows.
    if (tavern_events.GENERATE_BEFORE_COMBINE_PROMPTS) {
        eventOn(tavern_events.GENERATE_BEFORE_COMBINE_PROMPTS, onGenerationStarted);
    }
    // [Fix] Hook generation start for rollback
    eventOn(tavern_events.GENERATION_STARTED, onGenerationStarted);

    await initializeNasState();

    console.log('[NAS-Runner] Event listeners registered. Ready to process messages.');
    toastr.success('NAS Runner is active and initialized.', 'NAS Runner');

})();
