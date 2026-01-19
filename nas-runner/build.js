const fs = require('fs').promises;
const path = require('path');

async function build() {
    console.log('Starting standalone NAS runner build...');

    try {
        // Define paths
        const wasmPath = path.join(__dirname, '../nas-wasm-bridge/pkg/nas_wasm_bridge_bg.wasm');
        const gluePath = path.join(__dirname, '../nas-wasm-bridge/pkg/nas_wasm_bridge.js');
        const runnerLogicPath = path.join(__dirname, 'nas_runner.js');
        const outputPath = path.join(__dirname, 'dist/nas_runner.bundle.js');
        const outputDir = path.dirname(outputPath);

        // --- 1. Read files ---
        console.log('Reading WASM binary, glue code, and runner logic...');
        const wasmBinary = await fs.readFile(wasmPath);
        const glueCode = await fs.readFile(gluePath, 'utf8');
        const runnerLogic = await fs.readFile(runnerLogicPath, 'utf8');

        // --- 2. Encode WASM to Base64 ---
        const wasmBase64 = wasmBinary.toString('base64');
        console.log(`WASM binary encoded to Base64 string (${(wasmBase64.length / 1024).toFixed(2)} KB).`);

        // --- 3. Modify the glue code ---
        console.log('Modifying glue code to use embedded Base64 WASM...');
        
        // This is the Base64 decoding and ArrayBuffer conversion logic
        // that will be injected into the glue code.
        const injectionLogic = `
    const base64Wasm = "${wasmBase64}";
    const wasmBytes = new Uint8Array(atob(base64Wasm).split('').map(c => c.charCodeAt(0)));
    module_or_path = wasmBytes.buffer;
`;

        // We target the __wbg_init function and replace its module loading logic.
        // The regex finds the start of the function and the default URL initialization,
        // then replaces it with our Base64 decoding logic.
        const modifiedGlueCode = glueCode.replace(
            /async function __wbg_init\(module_or_path\) {[\s\S]*?if \(typeof module_or_path === 'undefined'\) {[\s\S]*?import\.meta\.url\);[\s\S]*?}/,
            `async function __wbg_init(module_or_path) {\n    if (wasm !== undefined) return wasm;\n${injectionLogic}`
        );
        
        if (modifiedGlueCode === glueCode) {
             throw new Error("Failed to modify the glue code. The replacement regex did not match. The glue code structure might have changed.");
        }
        
        console.log('Glue code successfully modified.');

        // --- 4. Combine and build the final script ---
        console.log('Combining modified glue code and runner logic...');

        // The wasm-pack output is an ES module, but we need a classic script.
        // We will modify the exports to attach them to the window object, making them globally accessible.
        const finalGlueCode = modifiedGlueCode
            .replace(/export default __wbg_init;/, 'window.init = __wbg_init;')
            .replace(/export \{ initSync \};/, '// export { initSync };')
            .replace(/\bexport function (\w+)\(/g, 'window.$1 = function $1(');

        const finalBundle = `
// --- Modified wasm-bindgen Glue Code ---
${finalGlueCode}

// --- NAS Runner Logic ---
${runnerLogic}
`;

        // --- 5. Write the final bundle ---
        await fs.mkdir(outputDir, { recursive: true });
        await fs.writeFile(outputPath, finalBundle);

        console.log(`\nBuild successful! Standalone runner is available at:\n${outputPath}`);
        
    } catch (error) {
        console.error('\nBuild failed:', error);
        process.exit(1);
    }
}

build();