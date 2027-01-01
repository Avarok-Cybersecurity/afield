// Runs the checks in WebAssembly: node run.mjs <core-checks.wasm>. The module imports nothing.
import { readFileSync } from 'node:fs';

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {});
if (instance.exports.main(0, 0) !== 0) throw new Error('the checks failed');
console.log('the core runs in WebAssembly');
