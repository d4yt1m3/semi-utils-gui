import UIKit
import WebKit

@main
final class App: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        window.rootViewController = Studio()
        window.makeKeyAndVisible()
        self.window = window
        return true
    }
}

final class Studio: UIViewController, WKScriptMessageHandler, WKNavigationDelegate, UIDocumentPickerDelegate {
    private var web: WKWebView!
    private var temp: URL?
    override var preferredStatusBarStyle: UIStatusBarStyle { .lightContent }

    override func viewDidLoad() {
        super.viewDidLoad()
        let config = WKWebViewConfiguration()
        config.userContentController.add(self, name: "save")
        web = WKWebView(frame: view.bounds, configuration: config)
        web.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.navigationDelegate = self
        view.addSubview(web)
        guard let page = Bundle.main.url(forResource: "index", withExtension: "html", subdirectory: "www") else {
            fatalError("Missing mobile assets")
        }
        web.loadFileURL(page, allowingReadAccessTo: page.deletingLastPathComponent())
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        decisionHandler(action.request.url?.isFileURL == true ? .allow : .cancel)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let payload = message.body as? String,
              let data = Data(base64Encoded: payload) else { finish("无法生成图片"); return }
        let file = FileManager.default.temporaryDirectory
            .appendingPathComponent("Semi-\(UUID().uuidString.prefix(8)).jpg")
        do {
            try data.write(to: file, options: .atomic)
            temp = file
            let picker = UIDocumentPickerViewController(forExporting: [file], asCopy: true)
            picker.delegate = self
            present(picker, animated: true)
        } catch { finish("保存失败") }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { finish("已取消保存") }
    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        finish(urls.isEmpty ? "已取消保存" : "已保存")
    }
    private func finish(_ text: String) {
        if let url = temp { try? FileManager.default.removeItem(at: url) }
        temp = nil
        web.evaluateJavaScript("window.exportResult('\(text)')")
    }
}
