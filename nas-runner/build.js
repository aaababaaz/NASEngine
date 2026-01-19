const fs = require('fs').promises;
const path = require('path');

async function build() {
    console.log('Starting standalone NAS runner build...');

    try {
        const wasmPath = path.join(__dirname, '../nas-wasm-bridge/pkg/nas_wasm_bridge_bg.wasm');
        const gluePath = path.join(__dirname, '../nas-wasm-bridge/pkg/nas_wasm_bridge.js');
        const runnerLogicPath = path.join(__dirname, 'nas_runner.js');
        const outputPath = path.join(__dirname, 'dist/nas_runner.bundle.js');
        const outputDir = path.dirname(outputPath);

        console.log('Reading files...');
        const wasmBinary = await fs.readFile(wasmPath);
        let glueCode = await fs.readFile(gluePath, 'utf8');
        const runnerLogic = await fs.readFile(runnerLogicPath, 'utf8');

        // --- 1. Encode WASM ---
        const wasmBase64 = wasmBinary.toString('base64');
        console.log(`WASM encoded (${(wasmBase64.length / 1024).toFixed(2)} KB).`);

        // --- 2. Inject WASM Loader (Robust Method) ---
        const injectionLogic = `
    const base64Wasm = "${wasmBase64}";
    const wasmBytes = new Uint8Array(atob(base64Wasm).split('').map(c => c.charCodeAt(0)));
    module_or_path = wasmBytes.buffer;
`;

        // Find the init function. It usually starts with "async function __wbg_init"
        // We inject our logic at the start of this function.
        let modifiedGlueCode = glueCode.replace(
            /(async\s+function\s+__wbg_init\s*\(([^)]*)\)\s*\{)/,
            `$1\n    if (wasm !== undefined) return wasm;\n${injectionLogic}`
        );

        if (modifiedGlueCode === glueCode) {
            throw new Error("Could not find __wbg_init function to inject WASM loader.");
        }

        // --- 3. De-modularize (Strip Exports) ---
        // Browser scripts don't support 'export', so we must remove them.
        // We will manually expose what we need later.

        // Remove "export default __wbg_init;" or "export { __wbg_init as default };"
        modifiedGlueCode = modifiedGlueCode.replace(/export\s+default\s+__wbg_init\s*;?/g, '');
        modifiedGlueCode = modifiedGlueCode.replace(/export\s+\{\s*__wbg_init\s+as\s+default\s*\}\s*;?/g, '');

        // Remove "export { initSync }"
        modifiedGlueCode = modifiedGlueCode.replace(/export\s+\{.*initSync.*\}\s*;?/g, '');

        // Remove "export function" -> "function"
        modifiedGlueCode = modifiedGlueCode.replace(/\bexport\s+function\s+/g, 'function ');

        // Remove any remaining export statements (e.g. export { execute_nas })
        modifiedGlueCode = modifiedGlueCode.replace(/^\s*export\s+\{.*\};?\s*$/gm, '');

        console.log('Glue code de-modularized.');

        // --- 4. Manual Window Exposure ---
        // Explicitly attach the functions we need to the window object.
        // We assume the function names are '__wbg_init' and 'execute_nas' based on Rust code.
        const windowExposure = `
// --- Expose to Window ---
window.init = __wbg_init;
if (typeof execute_nas === 'function') {
    window.execute_nas = execute_nas;
} else {
    console.error("[NAS Build] execute_nas function not found in glue code scope!");
}
`;

        // --- 5. Bundle ---
        const finalBundle = `
// --- Modified wasm-bindgen Glue Code ---
(function() { // Wrap in IIFE to avoid polluting global scope with internal vars
${modifiedGlueCode}
${windowExposure}
})();

// --- NAS Runner Logic ---
${runnerLogic}
`;

        await fs.mkdir(outputDir, { recursive: true });
        await fs.writeFile(outputPath, finalBundle);

        console.log(`\nBuild successful! Output: ${outputPath}`);

    } catch (error) {
        console.error('\nBuild failed:', error);
        process.exit(1);
    }
}

build();
        