// Signs the archives of a release with the key in AJAR_SIGNING_KEY, which only the owner of the repository has:
//   node scripts/release/sign.mjs <archive.zip>…     writes <archive.zip>.sig beside each
//   node scripts/release/sign.mjs --public           prints the half that is built into the app
//   node scripts/release/sign.mjs --new              makes a key and prints it; see docs/releasing.md
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { basename } from 'node:path';

/** What is signed: the archive's name, so an old one can't pass for a new one, and its content. */
const text = (name, bytes) => `${name}\n${createHash('sha256').update(bytes).digest('hex')}\n`;
/** The key as `--new` and `openssl genpkey -algorithm ed25519` print it, with or without its first and last line. */
export function readKey(pem) {
  const body = (pem ?? '').replace(/-----[^-]+-----|\s/g, '');
  if (!body) throw new Error('AJAR_SIGNING_KEY is empty. docs/releasing.md tells how to make the key.');
  const key = createPrivateKey({ key: Buffer.from(body, 'base64'), format: 'der', type: 'pkcs8' });
  if (key.asymmetricKeyType !== 'ed25519') throw new Error('AJAR_SIGNING_KEY is not an Ed25519 key.');
  return key;
}
export const signature = (key, name, bytes) => sign(null, Buffer.from(text(name, bytes)), key).toString('base64');
export const publicHalf = (key) => createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32).toString('base64');

if (import.meta.main ?? process.argv[1] === import.meta.filename) {
  const [first, ...rest] = process.argv.slice(2);
  if (first === '--new') {
    process.stdout.write(generateKeyPairSync('ed25519').privateKey.export({ format: 'pem', type: 'pkcs8' }));
  } else {
    const key = readKey(process.env.AJAR_SIGNING_KEY);
    if (first === '--public') console.log(publicHalf(key));
    else if (first) {
      for (const file of [first, ...rest]) {
        writeFileSync(`${file}.sig`, `${signature(key, basename(file), readFileSync(file))}\n`);
        console.log(`Signed ${basename(file)}`);
      }
    } else throw new Error('Name the archives to sign.');
  }
}
