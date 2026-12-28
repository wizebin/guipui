import UIKit

/// What Rust can ask of Swift. This one is `handle.call("buzz", "", |answer| ..)` there.
@MainActor
func addCalls() {
    Guipui.on("buzz") { call in
        UINotificationFeedbackGenerator().notificationOccurred(.success)
        call.answer()
    }
}
