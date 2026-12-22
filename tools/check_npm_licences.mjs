// Fails if a library that ships in the interface has a licence outside this list or doesn't come from npm's
// own registry. `deny.toml` does the same for the Rust libraries. Development tools are left out: they are not in the app.
import { readFileSync } from "node:fs";

const ALLOWED = ["MIT", "ISC", "Apache-2.0", "Apache-2.0 OR MIT", "BSD-2-Clause", "BSD-3-Clause", "PSF-2.0", "OFL-1.1"];

const lock = JSON.parse(readFileSync(process.argv[2] ?? "app/package-lock.json", "utf8"));
const shipped = Object.entries(lock.packages).filter(([path, p]) => path && !p.dev);
const refused = shipped.filter(([, p]) => !ALLOWED.includes(p.license) || !p.resolved?.startsWith("https://registry.npmjs.org/"));
for (const [path, p] of refused) console.error(`${path}: ${p.license ?? "no licence given"}, from ${p.resolved ?? "an unknown place"}`);
console.log(`${shipped.length} shipped libraries checked, ${refused.length} refused.`);
process.exit(refused.length || !shipped.length ? 1 : 0);
