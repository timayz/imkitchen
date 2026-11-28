# sparkling-secure-store

Custom Sparkling Method: a few small secrets kept where the platform keeps
secrets (see also `../keep-awake` and `../timer-alarm`). The app keeps one
thing in it, the session the api opened (`src/lib/session.ts`):
`sparkling-storage` writes SharedPreferences / UserDefaults in the clear,
which is no place for a token that signs someone in.

`SecureStore.get({key})`, `SecureStore.set({key, value})` and
`SecureStore.remove({key})`; keys and values are strings.

- Android: `SecureStore` encrypts each value with AES-256-GCM under a key
  that lives in the Android Keystore and never leaves it, and writes the
  result to a private SharedPreferences file. A value that no longer
  decrypts (the file restored from a backup onto another device, whose
  Keystore holds another key) reads as absent. The three methods are
  registered in `SparklingApplication.kt`.
- iOS: `SecureStoreKeychain` (`ios/Sources`) keeps each value as a generic
  password of the Keychain, readable after the first unlock and on this
  device only. The Keychain outlives the app: what a previous install left
  is dropped the first time the store is used. Auto-registered (direct
  `PipeMethod` subclasses); pod `ios/Sparkling-SecureStore.podspec`. Built by
  the `Mobile` workflow only.

Linked into the app with `npm install ./methods/secure-store` + `npm run autolink`.
