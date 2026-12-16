// Copyright 2025 The Sparkling Authors. All rights reserved.
// Licensed under the Apache License Version 2.0 that can be found in the
// LICENSE file in the root directory of this source tree.

import Foundation
import Sparkling
import SparklingMethod
import Sparkling_Router
import UIKit

class RouterServiceImpl: RouterService {
    /// Takes the page of `container` out from under the one just opened in
    /// its place. Not `SPKRouter.close(container:)`: Sparkling 2.0.1 takes
    /// any container for the top one (`SPKResponder.isTopViewController`
    /// compares the top page with itself) and pops, which here would be the
    /// page that was just opened.
    private func takeOut(_ container: PipeContainer?) {
        guard let responder = container as? UIResponder,
              let page = SPKRouter.viewController(for: responder),
              let navigation = page.navigationController else {
            return
        }
        let remove = {
            var stack = navigation.viewControllers
            // The page itself, or the one of the stack that holds it; never
            // the top one, which is what was opened.
            guard let index = stack.firstIndex(where: { $0 === page || page.isDescendant(of: $0) }),
                  index < stack.count - 1 else {
                return
            }
            stack.remove(at: index)
            navigation.setViewControllers(stack, animated: false)
        }
        // Once the new page is in: the stack is not to change under a push.
        if let coordinator = navigation.transitionCoordinator {
            coordinator.animate(alongsideTransition: nil) { _ in remove() }
        } else {
            remove()
        }
    }

    func closeContainer(withParams params: Sparkling_Router.CloseMethodParamModel, completion: @escaping SparklingMethod.PipeMethod.CompletionBlock) {
        if SPKRouter.close(container: params.context?.pipeContainer) {
            completion(.succeeded(), nil)
        } else {
            completion(.failed(message: "Unable to close the container"), nil)
        }
    }
    
    func openScheme(withParams params: Sparkling_Router.OpenMethodParamModel, completion: @escaping SparklingMethod.PipeMethod.CompletionBlock) {
        let urlString = params.scheme
        let context = HostPage.context()
        
        DispatchQueue.main.async {
            func openWithRouter(completionHandler: ((Bool) -> Void)? = nil) {
                if let (_, success) = SPKRouter.open(withURL: urlString, context: context), success {
                    completionHandler?(true)
                    completion(.succeeded(), nil)
                } else {
                    completionHandler?(false)
                    completion(.failed(message: "Failed to open URL"), nil)
                }
            }
            
            if params.useSysBrowser == true {
                let success = SPKRouter.openInSystemBrowser(withURL: urlString)
                if success {
                    completion(.succeeded(), nil)
                } else {
                    completion(.failed(message: "Failed to open URL in system browser"), nil)
                }
            } else {
                if params.replace == true && params.replaceType == "alwaysCloseBeforeOpen" {
                    if SPKRouter.close(container: params.context?.pipeContainer) {
                        print("Unable to close the container")
                    }
                    DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) {
                        openWithRouter()
                    }
                } else if params.replace == true {
                    openWithRouter { success in
                        if params.replaceType == "alwaysCloseAfterOpen" || (params.replaceType == "onlyCloseAfterOpenSucceed" && success) {
                            if success {
                                self.takeOut(params.context?.pipeContainer)
                            } else if !SPKRouter.close(container: params.context?.pipeContainer) {
                                print("Unable to close the container")
                            }
                        }
                    }
                } else {
                    openWithRouter()
                }
            }
        }
    }
}

private extension UIViewController {
    /// Whether this page is held, at any depth, by `other`.
    func isDescendant(of other: UIViewController) -> Bool {
        var held = parent
        while let current = held {
            if current === other {
                return true
            }
            held = current.parent
        }
        return false
    }
}
