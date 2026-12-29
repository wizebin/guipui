import AVFoundation
import MapKit
import UIKit
import WebKit

/// The views Rust gives room to, with `native("web", ..)` and so on.
@MainActor
func addCalls() {
    Guipui.view("web", web)
    Guipui.view("map", map)
    Guipui.view("camera", camera)
}

@MainActor
private func web(_ view: NativeView) -> UIView {
    let page = WKWebView()
    page.allowsBackForwardNavigationGestures = true
    view.scrolls = page.scrollView
    view.keep(page.observe(\.title) { page, _ in
        MainActor.assumeIsolated { view.tell("title", page.title ?? "") }
    })
    view.onData { data in
        guard let address = URL(string: "https://example.com/") else { return }
        // Going back is only for what was asked for by its address.
        page.loadSimulatedRequest(URLRequest(url: address), responseHTML: String(decoding: data, as: UTF8.self))
    }
    view.on("reload") { call in
        page.reload()
        call.answer()
    }
    view.on("back") { call in
        page.goBack()
        call.answer()
    }
    return page
}

/// It's given degrees north and degrees east.
@MainActor
private func map(_ view: NativeView) -> UIView {
    let map = MKMapView()
    view.takesDrags = true
    view.onData { data in
        let place = String(decoding: data, as: UTF8.self).split(separator: " ").compactMap { Double($0) }
        guard place.count == 2 else { return }
        let center = CLLocationCoordinate2D(latitude: place[0], longitude: place[1])
        map.setRegion(MKCoordinateRegion(center: center, latitudinalMeters: 2000, longitudinalMeters: 2000), animated: false)
    }
    return map
}

private final class CameraView: UIView {
    override static var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
}

@MainActor
private func camera(_ view: NativeView) -> UIView {
    let shown = CameraView()
    shown.backgroundColor = .darkGray
    let session = AVCaptureSession()
    let layer = shown.layer as? AVCaptureVideoPreviewLayer
    layer?.videoGravity = .resizeAspectFill
    layer?.session = session
    let queue = DispatchQueue(label: "camera")
    AVCaptureDevice.requestAccess(for: .video) { allowed in
        queue.async {
            guard allowed, let device = AVCaptureDevice.default(for: .video),
                  let input = try? AVCaptureDeviceInput(device: device), session.canAddInput(input)
            else { return }
            session.addInput(input)
            session.startRunning()
        }
    }
    view.onShown { shown in
        queue.async {
            if session.inputs.isEmpty { return }
            if shown { session.startRunning() } else { session.stopRunning() }
        }
    }
    view.onGone { queue.async { session.stopRunning() } }
    return shown
}
