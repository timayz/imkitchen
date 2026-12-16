import Foundation
import Security
import SparklingMethod

// `SecureStore.get` / `SecureStore.set` / `SecureStore.remove` (see
// ../../README.md): small secrets (the session token) in the Keychain. The
// classes subclass `PipeMethod` directly because
// `MethodRegistry.autoRegisterGlobalMethods` only picks up direct subclasses.

@objc(SecureStoreGetMethod)
public final class SecureStoreGetMethod: PipeMethod {
    public override var methodName: String { "SecureStore.get" }
    public override class func methodName() -> String { "SecureStore.get" }
    @objc public override var paramsModelClass: AnyClass { SecureStoreEntryParamModel.self }
    @objc public override var resultModelClass: AnyClass { SecureStoreGetResultModel.self }

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? SecureStoreEntryParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        guard let entry = params.entry, !entry.isEmpty else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "SecureStore.get: empty key"), result: nil)
            return
        }
        switch SecureStoreKeychain.get(entry) {
        case .success(let held):
            let result = SecureStoreGetResultModel()
            result.found = held != nil
            result.secret = held
            completionHandler.handleCompletion(status: .succeeded(), result: result)
        case .failure(let error):
            completionHandler.handleCompletion(status: .failed(message: "SecureStore.get failed: \(error.message)"), result: nil)
        }
    }
}

@objc(SecureStoreSetMethod)
public final class SecureStoreSetMethod: PipeMethod {
    public override var methodName: String { "SecureStore.set" }
    public override class func methodName() -> String { "SecureStore.set" }
    @objc public override var paramsModelClass: AnyClass { SecureStoreSetParamModel.self }
    @objc public override var resultModelClass: AnyClass { SecureStoreDoneResultModel.self }

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? SecureStoreSetParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        guard let entry = params.entry, !entry.isEmpty, let secret = params.secret else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "SecureStore.set: empty key or no value"), result: nil)
            return
        }
        switch SecureStoreKeychain.set(entry, secret) {
        case .success:
            let result = SecureStoreDoneResultModel()
            result.ok = true
            completionHandler.handleCompletion(status: .succeeded(), result: result)
        case .failure(let error):
            completionHandler.handleCompletion(status: .failed(message: "SecureStore.set failed: \(error.message)"), result: nil)
        }
    }
}

@objc(SecureStoreRemoveMethod)
public final class SecureStoreRemoveMethod: PipeMethod {
    public override var methodName: String { "SecureStore.remove" }
    public override class func methodName() -> String { "SecureStore.remove" }
    @objc public override var paramsModelClass: AnyClass { SecureStoreEntryParamModel.self }
    @objc public override var resultModelClass: AnyClass { SecureStoreDoneResultModel.self }

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? SecureStoreEntryParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        guard let entry = params.entry, !entry.isEmpty else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "SecureStore.remove: empty key"), result: nil)
            return
        }
        switch SecureStoreKeychain.remove(entry) {
        case .success:
            let result = SecureStoreDoneResultModel()
            result.ok = true
            completionHandler.handleCompletion(status: .succeeded(), result: result)
        case .failure(let error):
            completionHandler.handleCompletion(status: .failed(message: "SecureStore.remove failed: \(error.message)"), result: nil)
        }
    }
}

// MARK: - Keychain

struct SecureStoreError: Error {
    let message: String

    init(_ status: OSStatus) {
        let said = SecCopyErrorMessageString(status, nil) as String?
        message = said.map { "\($0) (\(status))" } ?? "OSStatus \(status)"
    }
}

/// Each value is a generic password of the Keychain, under one service.
/// Readable after the first unlock, so a page woken in the background still
/// finds the session, and on this device only: it is in no backup.
enum SecureStoreKeychain {
    private static let service = "app.imkitchen.securestore"
    /// Set in the app's own defaults, which go with the app when it is
    /// deleted, unlike the Keychain.
    private static let installedFlag = "app.imkitchen.securestore.installed"
    private static let lock = NSLock()

    static func get(_ entry: String) -> Result<String?, SecureStoreError> {
        lock.lock()
        defer { lock.unlock() }
        dropWhatAPreviousInstallLeft()

        var query = item(entry)
        query[kSecReturnData as String] = true
        query[kSecMatchLimit as String] = kSecMatchLimitOne
        var found: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &found)
        switch status {
        case errSecSuccess:
            let held = (found as? Data).flatMap { String(data: $0, encoding: .utf8) }
            return .success(held)
        case errSecItemNotFound:
            return .success(nil)
        default:
            return .failure(SecureStoreError(status))
        }
    }

    static func set(_ entry: String, _ secret: String) -> Result<Void, SecureStoreError> {
        lock.lock()
        defer { lock.unlock() }
        dropWhatAPreviousInstallLeft()

        let data = Data(secret.utf8)
        let updated = SecItemUpdate(
            item(entry) as CFDictionary,
            [kSecValueData as String: data] as CFDictionary
        )
        if updated == errSecSuccess {
            return .success(())
        }
        guard updated == errSecItemNotFound else {
            return .failure(SecureStoreError(updated))
        }
        var attributes = item(entry)
        attributes[kSecValueData as String] = data
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        let added = SecItemAdd(attributes as CFDictionary, nil)
        return added == errSecSuccess ? .success(()) : .failure(SecureStoreError(added))
    }

    static func remove(_ entry: String) -> Result<Void, SecureStoreError> {
        lock.lock()
        defer { lock.unlock() }
        dropWhatAPreviousInstallLeft()

        let status = SecItemDelete(item(entry) as CFDictionary)
        if status == errSecSuccess || status == errSecItemNotFound {
            return .success(())
        }
        return .failure(SecureStoreError(status))
    }

    private static func item(_ entry: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: entry,
        ]
    }

    /// The Keychain outlives the app: without this, deleting imkitchen and
    /// installing it again would find the previous install's session.
    private static func dropWhatAPreviousInstallLeft() {
        let defaults = UserDefaults.standard
        if defaults.bool(forKey: installedFlag) {
            return
        }
        let everything: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
        ]
        SecItemDelete(everything as CFDictionary)
        defaults.set(true, forKey: installedFlag)
    }
}

// MARK: - Models

/// The parameters of `get` and `remove`.
@objc(SecureStoreEntryParamModel)
public class SecureStoreEntryParamModel: SPKMethodModel {
    // `key` is the JSON key; the property stays clear of key-value coding's names.
    // Not among `requiredKeyPaths`: Sparkling looks for those under the JSON
    // key, then again under the name of the property, and refuses the call
    // when the two differ. `call` refuses an empty key itself.
    @objc public var entry: String?

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["entry": "key"]
    }
}

@objc(SecureStoreSetParamModel)
public class SecureStoreSetParamModel: SPKMethodModel {
    @objc public var entry: String?
    // `value` is the JSON key, for the same reason.
    @objc public var secret: String?

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["entry": "key", "secret": "value"]
    }
}

@objc(SecureStoreGetResultModel)
public class SecureStoreGetResultModel: SPKMethodModel {
    @objc public var found: Bool = false
    @objc public var secret: String?

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["found": "found", "secret": "value"]
    }

    // The answer is written from the names of the properties, not from the
    // JSON keys above.
    public override func toDict() throws -> [String: Any]? {
        var dict: [String: Any] = ["found": found]
        if let secret = secret {
            dict["value"] = secret
        }
        return dict
    }
}

/// What `set` and `remove` answer.
@objc(SecureStoreDoneResultModel)
public class SecureStoreDoneResultModel: SPKMethodModel {
    @objc public var ok: Bool = false

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["ok": "ok"]
    }
}
