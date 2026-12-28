import LocalAuthentication
import PhotosUI
import SwiftUI
import UIKit

/// What Rust can ask of Swift.
@MainActor
func addCalls() {
    Guipui.on("share", share)
    Guipui.on("unlock", unlock)
    Guipui.on("photo", pickPhoto)
    Guipui.on("rate", rate)
    Guipui.on("buzz") { call in
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        call.answer()
    }
    tellOfBattery()
}

@MainActor
private func share(_ call: Call) {
    guard let screen = Guipui.screen else { return call.fail("there's nowhere to show it") }
    let sheet = UIActivityViewController(activityItems: [call.text], applicationActivities: nil)
    // An iPad has it point at something.
    sheet.popoverPresentationController?.sourceView = screen.view
    sheet.popoverPresentationController?.sourceRect = CGRect(x: screen.view.bounds.midX, y: 80, width: 0, height: 0)
    sheet.completionWithItemsHandler = { _, shared, _, problem in
        if let problem {
            call.fail(problem.localizedDescription)
        } else {
            call.answer(shared ? "Shared" : "Not shared")
        }
    }
    screen.present(sheet, animated: true)
}

@MainActor
private func unlock(_ call: Call) {
    LAContext().evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Show that it's you.") { done, problem in
        if done {
            call.answer("Unlocked")
        } else {
            call.fail(problem?.localizedDescription ?? "it wasn't unlocked")
        }
    }
}

@MainActor
private func pickPhoto(_ call: Call) {
    guard let screen = Guipui.screen else { return call.fail("there's nowhere to show it") }
    var wanted = PHPickerConfiguration()
    wanted.filter = .images
    let picker = PHPickerViewController(configuration: wanted)
    let picked = Picked(call)
    picker.delegate = picked
    // The picker doesn't keep its delegate.
    objc_setAssociatedObject(picker, "picked", picked, .OBJC_ASSOCIATION_RETAIN)
    screen.present(picker, animated: true)
}

private final class Picked: NSObject, PHPickerViewControllerDelegate {
    private static let most: CGFloat = 1024

    private let call: Call

    init(_ call: Call) {
        self.call = call
    }

    func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
        picker.dismiss(animated: true)
        let call = self.call
        guard let chosen = results.first?.itemProvider else { return call.fail("nothing was picked") }
        chosen.loadObject(ofClass: UIImage.self) { photo, problem in
            guard let photo = photo as? UIImage, let png = Picked.smaller(photo).pngData() else {
                return call.fail(problem?.localizedDescription ?? "it couldn't be read")
            }
            call.answer(png)
        }
    }

    private static func smaller(_ photo: UIImage) -> UIImage {
        let scale = min(1, most / max(photo.size.width, photo.size.height))
        let size = CGSize(width: (photo.size.width * scale).rounded(), height: (photo.size.height * scale).rounded())
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        return UIGraphicsImageRenderer(size: size, format: format).image { _ in
            photo.draw(in: CGRect(origin: .zero, size: size))
        }
    }
}

@MainActor
private func rate(_ call: Call) {
    guard let screen = Guipui.screen else { return call.fail("there's nowhere to show it") }
    let shown = UIHostingController(rootView: Rating { stars in
        call.answer("\(stars)")
        screen.dismiss(animated: true)
    })
    screen.present(shown, animated: true)
}

private struct Rating: View {
    let done: (Int) -> Void

    @State private var stars = 0

    var body: some View {
        VStack(spacing: 28) {
            Text("How is it so far?").font(.title2.bold())
            HStack(spacing: 12) {
                ForEach(1..<6) { star in
                    Button {
                        stars = star
                    } label: {
                        Image(systemName: star <= stars ? "star.fill" : "star").font(.largeTitle)
                    }
                    .accessibilityLabel("\(star) of 5")
                }
            }
            .foregroundColor(.orange)
            Button("Send") { done(stars) }
                .buttonStyle(.borderedProminent)
                .disabled(stars == 0)
        }
        .padding(32)
    }
}

@MainActor
private func tellOfBattery() {
    let device = UIDevice.current
    device.isBatteryMonitoringEnabled = true
    let tell: @Sendable (Notification?) -> Void = { _ in
        MainActor.assumeIsolated {
            // It's -1 where there's none to look at, as in the simulator.
            if UIDevice.current.batteryLevel >= 0 {
                Guipui.tell("battery", "\(Int((UIDevice.current.batteryLevel * 100).rounded()))")
            }
        }
    }
    NotificationCenter.default.addObserver(
        forName: UIDevice.batteryLevelDidChangeNotification, object: nil, queue: .main, using: tell
    )
    tell(nil)
}
