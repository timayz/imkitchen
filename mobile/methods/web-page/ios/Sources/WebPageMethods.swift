import Foundation
import SparklingMethod
import UIKit
import WebKit

// `WebPage.open` and `WebPage.picture` (see ../../README.md). Each class
// subclasses `PipeMethod` directly because
// `MethodRegistry.autoRegisterGlobalMethods` only picks up direct subclasses.
//
// `WebPage.open`: a page of the web shown to the
// person in a `WKWebView`, which they pass the checks of its site in, and
// handed over as it is shown when they say it is the one.

@objc(WebPageOpenMethod)
public final class WebPageOpenMethod: PipeMethod {
    public override var methodName: String { "WebPage.open" }
    public override class func methodName() -> String { "WebPage.open" }
    @objc public override var paramsModelClass: AnyClass { WebPageOpenParamModel.self }
    @objc public override var resultModelClass: AnyClass { WebPageOpenResultModel.self }

    /// The page that is shown, for as long as it is.
    private static var shown: UIViewController?

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? WebPageOpenParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        let asked = (params.url ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: asked),
              let scheme = url.scheme?.lowercased(), webPageSchemes.contains(scheme),
              let host = url.host, !host.isEmpty else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "WebPage.open: not the address of a page"), result: nil)
            return
        }
        let maxBytes = Int(params.maxBytes)
        guard maxBytes > 0 else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "WebPage.open: maxBytes out of bounds"), result: nil)
            return
        }
        guard #available(iOS 13, *) else {
            completionHandler.handleCompletion(status: .failed(message: "WebPage.open needs iOS 13"), result: nil)
            return
        }
        let doneLabel = params.doneLabel ?? ""
        let cancelLabel = params.cancelLabel ?? ""
        let hint = params.hint ?? ""
        DispatchQueue.main.async {
            guard WebPageOpenMethod.shown == nil else {
                completionHandler.handleCompletion(status: .failed(message: "WebPage.open: a page is already shown"), result: nil)
                return
            }
            guard let presenter = WebPageOpenMethod.presenter() else {
                completionHandler.handleCompletion(status: .failed(message: "WebPage.open: nothing to show the page from"), result: nil)
                return
            }
            let page = WebPageViewController(url: url, doneLabel: doneLabel, cancelLabel: cancelLabel, hint: hint, maxBytes: maxBytes) { answer in
                WebPageOpenMethod.shown = nil
                let result = WebPageOpenResultModel()
                switch answer {
                case .taken(let url, let html):
                    result.taken = true
                    result.url = url
                    result.html = html
                    completionHandler.handleCompletion(status: .succeeded(), result: result)
                case .tooLarge:
                    result.taken = true
                    result.tooLarge = true
                    completionHandler.handleCompletion(status: .succeeded(), result: result)
                case .left:
                    result.taken = false
                    completionHandler.handleCompletion(status: .succeeded(), result: result)
                case .failed(let reason):
                    completionHandler.handleCompletion(status: .failed(message: "WebPage.open failed: \(reason)"), result: nil)
                }
            }
            let navigation = UINavigationController(rootViewController: page)
            navigation.modalPresentationStyle = .fullScreen
            WebPageOpenMethod.shown = navigation
            presenter.present(navigation, animated: true)
        }
    }

    /// The view controller in front: the page that asked.
    @available(iOS 13, *)
    private static func presenter() -> UIViewController? {
        let windows = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap { $0.windows }
        var top = (windows.first { $0.isKeyWindow } ?? windows.first)?.rootViewController
        while let presented = top?.presentedViewController {
            top = presented
        }
        return top
    }
}

// MARK: - Page

/// What a page is fetched over.
private let webPageSchemes: Set<String> = ["http", "https"]

@available(iOS 13, *)
private final class WebPageViewController: UIViewController, WKNavigationDelegate {
    enum Answer {
        /// The address the page is shown at, and the page.
        case taken(String, String)
        /// The page weighs more than what was asked for at most.
        case tooLarge
        /// The person left without taking the page.
        case left
        case failed(String)
    }

    private let url: URL
    private let hint: String
    private let maxBytes: Int
    private var answer: ((Answer) -> Void)?
    private let web = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
    private let progress = UIProgressView(progressViewStyle: .bar)
    private var loading: NSKeyValueObservation?
    private lazy var done = UIBarButtonItem(title: nil, style: .done, target: self, action: #selector(take))
    private lazy var cancel = UIBarButtonItem(title: nil, style: .plain, target: self, action: #selector(leave))

    init(url: URL, doneLabel: String, cancelLabel: String, hint: String, maxBytes: Int, answer: @escaping (Answer) -> Void) {
        self.url = url
        self.hint = hint
        self.maxBytes = maxBytes
        self.answer = answer
        super.init(nibName: nil, bundle: nil)
        done.title = doneLabel
        cancel.title = cancelLabel
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not used")
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        navigationItem.title = url.host
        navigationItem.leftBarButtonItem = cancel
        // A page to read has no label for it: nothing is taken.
        if !(done.title ?? "").isEmpty {
            navigationItem.rightBarButtonItem = done
        }
        // Nothing to take until a page is shown.
        done.isEnabled = false

        let stack = UIStackView()
        stack.axis = .vertical
        stack.translatesAutoresizingMaskIntoConstraints = false
        if !hint.isEmpty {
            let said = UILabel()
            said.text = hint
            said.font = .preferredFont(forTextStyle: .footnote)
            said.textColor = .secondaryLabel
            said.numberOfLines = 0
            let padded = UIStackView(arrangedSubviews: [said])
            padded.isLayoutMarginsRelativeArrangement = true
            padded.layoutMargins = UIEdgeInsets(top: 8, left: 16, bottom: 8, right: 16)
            stack.addArrangedSubview(padded)
        }
        stack.addArrangedSubview(progress)
        stack.addArrangedSubview(web)
        view.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            stack.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            stack.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])

        web.navigationDelegate = self
        web.allowsBackForwardNavigationGestures = true
        loading = web.observe(\.estimatedProgress, options: [.new]) { [weak self] web, _ in
            self?.progress.progress = Float(web.estimatedProgress)
            self?.progress.isHidden = web.estimatedProgress >= 1
        }
        web.load(URLRequest(url: url))
    }

    /// Answers once.
    private func finish(_ said: Answer) {
        guard let answer = self.answer else { return }
        self.answer = nil
        loading = nil
        dismiss(animated: true) {
            answer(said)
        }
    }

    @objc private func leave() {
        finish(.left)
    }

    /// Hands over the page as it is shown now.
    @objc private func take() {
        done.isEnabled = false
        let shownAt = web.url?.absoluteString ?? url.absoluteString
        let maxBytes = self.maxBytes
        // A page too heavy to be handed over does not cross to this side.
        let script = "(function(){var e=document.documentElement;if(!e)return '';"
            + "var h=e.outerHTML;return h.length>\(maxBytes)?null:h})()"
        web.evaluateJavaScript(script) { [weak self] said, error in
            guard let self = self else { return }
            if let error = error {
                self.finish(.failed(error.localizedDescription))
            } else if let html = said as? String {
                self.finish(html.utf8.count > maxBytes ? .tooLarge : .taken(shownAt, html))
            } else {
                self.finish(.tooLarge)
            }
        }
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) {
        if let host = webView.url?.host {
            navigationItem.title = host
        }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        if answer != nil {
            done.isEnabled = true
        }
    }

    /// Pages only: a link that opens another app goes nowhere.
    func webView(_ webView: WKWebView, decidePolicyFor navigationAction: WKNavigationAction, decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let scheme = navigationAction.request.url?.scheme?.lowercased() else {
            decisionHandler(.cancel)
            return
        }
        // A frame may hold a page of its own making (`about:`, `blob:`).
        let page = webPageSchemes.contains(scheme) || navigationAction.targetFrame?.isMainFrame == false
        if page && navigationAction.targetFrame == nil {
            // A link that asks for a window of its own is followed here.
            webView.load(navigationAction.request)
            decisionHandler(.cancel)
            return
        }
        decisionHandler(page ? .allow : .cancel)
    }
}

// MARK: - Picture

// `WebPage.picture` (see ../../README.md): a picture fetched the way the web
// view fetches those of a page it shows, for a site that refuses them to
// the api.

@objc(WebPagePictureMethod)
public final class WebPagePictureMethod: PipeMethod {
    public override var methodName: String { "WebPage.picture" }
    public override class func methodName() -> String { "WebPage.picture" }
    @objc public override var paramsModelClass: AnyClass { WebPagePictureParamModel.self }
    @objc public override var resultModelClass: AnyClass { WebPagePictureResultModel.self }

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? WebPagePictureParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        let asked = (params.url ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard let url = URL(string: asked),
              let scheme = url.scheme?.lowercased(), webPageSchemes.contains(scheme),
              let host = url.host, !host.isEmpty,
              let site = URL(string: "/", relativeTo: url)?.absoluteURL else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "WebPage.picture: not the address of a picture"), result: nil)
            return
        }
        let maxBytes = Int(params.maxBytes)
        guard maxBytes > 0 else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "WebPage.picture: maxBytes out of bounds"), result: nil)
            return
        }
        guard #available(iOS 14, *) else {
            // No script that waits for an answer before iOS 14.
            completionHandler.handleCompletion(status: .succeeded(), result: WebPagePictureResultModel())
            return
        }
        DispatchQueue.main.async {
            PictureFetch(site: site, url: url.absoluteString, maxBytes: maxBytes) { picture in
                let result = WebPagePictureResultModel()
                if let (base64, mimeType) = picture {
                    result.had = true
                    result.base64 = base64
                    result.mimeType = mimeType
                }
                completionHandler.handleCompletion(status: .succeeded(), result: result)
            }.start()
        }
    }
}

/// Fetches one picture with a web view nobody sees: the browser the person
/// passed the checks of the site in, with the cookies that say so. It holds
/// an empty page of ours, said to be at `site` (where the picture is), whose
/// one script asks for the picture: a request of the site to itself. Nothing
/// of the site is run here.
@available(iOS 14, *)
private final class PictureFetch: NSObject, WKNavigationDelegate {
    /// Those under way: nothing else holds them.
    private static var running = Set<PictureFetch>()
    private static let timeout: TimeInterval = 20

    /// Asks for the picture as a page of its site would, in the kinds the
    /// api keeps, and answers it as a `data:` address: `null` without one.
    private static let script = """
        const answer = await fetch(url, {
          credentials: 'include',
          headers: { Accept: 'image/webp,image/jpeg,image/png,image/gif' },
        });
        if (!answer.ok) return null;
        const picture = await answer.blob();
        if (picture.size > maxBytes) return null;
        return await new Promise((resolve) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result));
          reader.onerror = () => resolve(null);
          reader.readAsDataURL(picture);
        });
        """

    private let site: URL
    private let url: String
    private let maxBytes: Int
    private var answer: (((String, String)?) -> Void)?
    private let web = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
    private var asked = false

    init(site: URL, url: String, maxBytes: Int, answer: @escaping ((String, String)?) -> Void) {
        self.site = site
        self.url = url
        self.maxBytes = maxBytes
        self.answer = answer
        super.init()
    }

    func start() {
        PictureFetch.running.insert(self)
        web.navigationDelegate = self
        web.loadHTMLString("<!doctype html><html><head></head><body></body></html>", baseURL: site)
        DispatchQueue.main.asyncAfter(deadline: .now() + PictureFetch.timeout) { [weak self] in
            self?.end(nil)
        }
    }

    /// Answers once.
    private func end(_ picture: (String, String)?) {
        guard let answer = self.answer else { return }
        self.answer = nil
        web.navigationDelegate = nil
        web.stopLoading()
        PictureFetch.running.remove(self)
        answer(picture)
    }

    /// The picture a `data:<type>;base64,<bytes>` address holds.
    private static func read(_ address: String) -> (String, String)? {
        guard let comma = address.firstIndex(of: ",") else { return nil }
        let head = address[..<comma]
        let base64 = address[address.index(after: comma)...]
        guard head.hasPrefix("data:"), head.hasSuffix(";base64"), !base64.isEmpty else { return nil }
        return (String(base64), String(head.dropFirst("data:".count).dropLast(";base64".count)))
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        if asked { return }
        asked = true
        let arguments: [String: Any] = ["url": url, "maxBytes": maxBytes]
        webView.callAsyncJavaScript(PictureFetch.script, arguments: arguments, in: nil, in: .page) { [weak self] said in
            guard case .success(let value) = said, let address = value as? String else {
                self?.end(nil)
                return
            }
            self?.end(PictureFetch.read(address))
        }
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        end(nil)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        end(nil)
    }
}

// MARK: - Models

@objc(WebPageOpenParamModel)
public class WebPageOpenParamModel: SPKMethodModel {
    /// The address of the page to show, http or https.
    @objc public var url: String?
    /// What the button that takes the page says: empty for a page to read.
    @objc public var doneLabel: String?
    /// What the button that leaves without taking it says.
    @objc public var cancelLabel: String?
    /// A line said above the page: what to do there.
    @objc public var hint: String?
    /// The most the page may weigh, in bytes of UTF-8.
    @objc public var maxBytes: Double = 0

    public override class func requiredKeyPaths() -> Set<String>? { ["url", "cancelLabel", "maxBytes"] }

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["url": "url", "doneLabel": "doneLabel", "cancelLabel": "cancelLabel", "hint": "hint", "maxBytes": "maxBytes"]
    }
}

@objc(WebPageOpenResultModel)
public class WebPageOpenResultModel: SPKMethodModel {
    @objc public var taken: Bool = false
    @objc public var tooLarge: Bool = false
    @objc public var url: String?
    @objc public var html: String?

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["taken": "taken", "tooLarge": "tooLarge", "url": "url", "html": "html"]
    }
}

@objc(WebPagePictureParamModel)
public class WebPagePictureParamModel: SPKMethodModel {
    /// The address of the picture, http or https.
    @objc public var url: String?
    /// The most the picture may weigh, in bytes.
    @objc public var maxBytes: Double = 0

    public override class func requiredKeyPaths() -> Set<String>? { ["url", "maxBytes"] }

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["url": "url", "maxBytes": "maxBytes"]
    }
}

@objc(WebPagePictureResultModel)
public class WebPagePictureResultModel: SPKMethodModel {
    @objc public var had: Bool = false
    @objc public var base64: String?
    @objc public var mimeType: String?

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["had": "had", "base64": "base64", "mimeType": "mimeType"]
    }
}
