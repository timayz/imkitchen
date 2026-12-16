import Foundation
import PhotosUI
import SparklingMethod
import UIKit

// `Picture.choose` (see ../../README.md): the photo picker of the system,
// which hands back the one picture the user chose in it and asks for no
// access to the others. The class subclasses `PipeMethod` directly because
// `MethodRegistry.autoRegisterGlobalMethods` only picks up direct subclasses.

@objc(PictureChooseMethod)
public final class PictureChooseMethod: PipeMethod {
    public override var methodName: String { "Picture.choose" }
    public override class func methodName() -> String { "Picture.choose" }
    @objc public override var paramsModelClass: AnyClass { PictureChooseParamModel.self }
    @objc public override var resultModelClass: AnyClass { PictureChooseResultModel.self }

    /// The picker that is open, kept for as long as it is: it is its own delegate.
    private static var open: AnyObject?

    @objc public override func call(withParamModel paramModel: Any, completionHandler: CompletionHandlerProtocol) {
        guard let params = paramModel as? PictureChooseParamModel else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Invalid parameter model type"), result: nil)
            return
        }
        let maxSize = CGFloat(params.maxSize)
        let quality = CGFloat(params.quality) / 100
        guard maxSize > 0, quality > 0, quality <= 1 else {
            completionHandler.handleCompletion(status: .invalidParameter(message: "Picture.choose: maxSize or quality out of bounds"), result: nil)
            return
        }
        guard #available(iOS 14, *) else {
            completionHandler.handleCompletion(status: .failed(message: "Picture.choose needs iOS 14"), result: nil)
            return
        }
        DispatchQueue.main.async {
            guard PictureChooseMethod.open == nil else {
                completionHandler.handleCompletion(status: .failed(message: "Picture.choose: a picker is already open"), result: nil)
                return
            }
            guard let presenter = PictureChooseMethod.presenter() else {
                completionHandler.handleCompletion(status: .failed(message: "Picture.choose: nothing to present the picker from"), result: nil)
                return
            }
            let chooser = PictureChooser(maxSize: maxSize, quality: quality) { answer in
                PictureChooseMethod.open = nil
                switch answer {
                case .chosen(let jpeg, let size):
                    let result = PictureChooseResultModel()
                    result.chosen = true
                    result.base64 = jpeg.base64EncodedString()
                    result.mimeType = "image/jpeg"
                    result.width = Double(size.width)
                    result.height = Double(size.height)
                    completionHandler.handleCompletion(status: .succeeded(), result: result)
                case .left:
                    let result = PictureChooseResultModel()
                    result.chosen = false
                    completionHandler.handleCompletion(status: .succeeded(), result: result)
                case .failed(let reason):
                    completionHandler.handleCompletion(status: .failed(message: "Picture.choose failed: \(reason)"), result: nil)
                }
            }
            PictureChooseMethod.open = chooser
            presenter.present(chooser.picker, animated: true)
        }
    }

    /// The view controller in front: the page that asked.
    @available(iOS 14, *)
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

// MARK: - Picker

@available(iOS 14, *)
private final class PictureChooser: NSObject, PHPickerViewControllerDelegate, UIAdaptivePresentationControllerDelegate {
    enum Answer {
        case chosen(Data, CGSize)
        /// The user left the picker without choosing.
        case left
        case failed(String)
    }

    let picker: PHPickerViewController
    private let maxSize: CGFloat
    private let quality: CGFloat
    private var answer: ((Answer) -> Void)?

    init(maxSize: CGFloat, quality: CGFloat, answer: @escaping (Answer) -> Void) {
        var configuration = PHPickerConfiguration()
        configuration.filter = .images
        configuration.selectionLimit = 1
        picker = PHPickerViewController(configuration: configuration)
        self.maxSize = maxSize
        self.quality = quality
        self.answer = answer
        super.init()
        picker.delegate = self
        picker.presentationController?.delegate = self
    }

    /// Answers once, on the main queue.
    private func finish(_ said: Answer) {
        DispatchQueue.main.async {
            guard let answer = self.answer else { return }
            self.answer = nil
            answer(said)
        }
    }

    func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
        picker.dismiss(animated: true)
        guard let provider = results.first?.itemProvider else {
            finish(.left)
            return
        }
        guard provider.canLoadObject(ofClass: UIImage.self) else {
            finish(.failed("not a picture"))
            return
        }
        let maxSize = self.maxSize
        let quality = self.quality
        provider.loadObject(ofClass: UIImage.self) { [weak self] object, error in
            guard let image = object as? UIImage else {
                self?.finish(.failed(error?.localizedDescription ?? "not a picture"))
                return
            }
            guard let (jpeg, size) = PictureChooser.jpeg(of: image, maxSize: maxSize, quality: quality) else {
                self?.finish(.failed("the picture cannot be written as a JPEG"))
                return
            }
            self?.finish(.chosen(jpeg, size))
        }
    }

    /// Swiped away.
    func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        finish(.left)
    }

    /// `image` as a JPEG, upright, scaled down to `maxSize` on its longest
    /// side when it is larger, never enlarged.
    private static func jpeg(of image: UIImage, maxSize: CGFloat, quality: CGFloat) -> (Data, CGSize)? {
        let longest = max(image.size.width, image.size.height)
        guard longest > 0 else { return nil }
        let scale = min(1, maxSize / longest)
        let size = CGSize(
            width: max(1, (image.size.width * scale).rounded()),
            height: max(1, (image.size.height * scale).rounded())
        )
        let format = UIGraphicsImageRendererFormat()
        // Pixels, not points; and no transparency in a JPEG: what is
        // see-through is shown on white.
        format.scale = 1
        format.opaque = true
        let drawn = UIGraphicsImageRenderer(size: size, format: format).image { context in
            UIColor.white.setFill()
            context.fill(CGRect(origin: .zero, size: size))
            // Drawing applies the orientation the camera noted.
            image.draw(in: CGRect(origin: .zero, size: size))
        }
        guard let data = drawn.jpegData(compressionQuality: quality) else { return nil }
        return (data, size)
    }
}

// MARK: - Models

@objc(PictureChooseParamModel)
public class PictureChooseParamModel: SPKMethodModel {
    /// The most pixels the answer holds on its longest side.
    @objc public var maxSize: Double = 0
    /// JPEG quality, 1 to 100.
    @objc public var quality: Double = 0

    public override class func requiredKeyPaths() -> Set<String>? { ["maxSize", "quality"] }

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["maxSize": "maxSize", "quality": "quality"]
    }
}

@objc(PictureChooseResultModel)
public class PictureChooseResultModel: SPKMethodModel {
    @objc public var chosen: Bool = false
    @objc public var base64: String?
    @objc public var mimeType: String?
    @objc public var width: Double = 0
    @objc public var height: Double = 0

    @objc public override class func jsonKeyPathsByPropertyKey() -> [AnyHashable: Any] {
        ["chosen": "chosen", "base64": "base64", "mimeType": "mimeType", "width": "width", "height": "height"]
    }
}
