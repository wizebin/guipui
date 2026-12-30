//! Hears of an iPhone's game controllers.

use std::ptr::NonNull;
use std::sync::LazyLock;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use guipui::geometry::Point;
use objc2::rc::Retained;
use objc2_foundation::{NSNotification, NSNotificationCenter};
use objc2_game_controller::{
    GCController, GCControllerButtonInput, GCControllerDidConnectNotification, GCControllerDidDisconnectNotification,
    GCControllerDirectionPad, GCControllerElement, GCDevice, GCExtendedGamepad,
};

use crate::pad::reader::tell;
use crate::pad::told::Told;
use crate::pad::{Pad, PadButton};

/// The main one waits for a frame that takes long, and by then what was pressed may have been let go of.
static TELLING: LazyLock<DispatchRetained<DispatchQueue>> = LazyLock::new(|| DispatchQueue::new("guipui.pads", None));

fn leant(stick: &GCControllerDirectionPad) -> Point {
    // SAFETY: it only reads what the system keeps up to date.
    unsafe { Point::new(stick.xAxis().value(), -stick.yAxis().value()) }
}

fn pad_of(id: usize, name: &str, pad: &GCExtendedGamepad) -> Pad {
    let down = |button: Option<Retained<GCControllerButtonInput>>| {
        // SAFETY: as above.
        button.is_some_and(|button| unsafe { button.isPressed() })
    };
    // SAFETY: as above.
    unsafe {
        let (cross, left, right) = (pad.dpad(), pad.leftTrigger(), pad.rightTrigger());
        let buttons = [
            (PadButton::South, down(Some(pad.buttonA()))),
            (PadButton::East, down(Some(pad.buttonB()))),
            (PadButton::West, down(Some(pad.buttonX()))),
            (PadButton::North, down(Some(pad.buttonY()))),
            (PadButton::Up, down(Some(cross.up()))),
            (PadButton::Down, down(Some(cross.down()))),
            (PadButton::Left, down(Some(cross.left()))),
            (PadButton::Right, down(Some(cross.right()))),
            (PadButton::LeftShoulder, down(Some(pad.leftShoulder()))),
            (PadButton::RightShoulder, down(Some(pad.rightShoulder()))),
            (PadButton::LeftTrigger, left.isPressed()),
            (PadButton::RightTrigger, right.isPressed()),
            (PadButton::LeftStick, down(pad.leftThumbstickButton())),
            (PadButton::RightStick, down(pad.rightThumbstickButton())),
            (PadButton::Select, down(pad.buttonOptions())),
            (PadButton::Start, down(Some(pad.buttonMenu()))),
            (PadButton::Home, down(pad.buttonHome())),
        ];
        Pad {
            id,
            name: name.to_owned(),
            buttons: buttons.into_iter().filter(|(_, down)| *down).map(|(button, _)| button).collect(),
            left: leant(&pad.leftThumbstick()),
            right: leant(&pad.rightThumbstick()),
            left_trigger: left.value(),
            right_trigger: right.value(),
        }
    }
}

fn id_of(controller: &GCController) -> usize {
    std::ptr::from_ref(controller) as usize
}

fn came(controller: &GCController) {
    // SAFETY: the system lets them be read on the queue that's told of them.
    unsafe {
        let Some(pad) = controller.extendedGamepad() else { return };
        let name = controller.vendorName().map_or_else(String::new, |name| name.to_string());
        let id = id_of(controller);
        // In turn with what's told as it's used, so that nothing comes after it has gone.
        let now = pad_of(id, &name, &pad);
        TELLING.exec_async(move || {
            tell(Told::Here(now));
        });
        let changed = RcBlock::new(move |pad: NonNull<GCExtendedGamepad>, _: NonNull<GCControllerElement>| {
            tell(Told::Here(pad_of(id, &name, pad.as_ref())));
        });
        controller.setHandlerQueue(&TELLING);
        pad.setValueChangedHandler(RcBlock::as_ptr(&changed));
    }
}

fn went(controller: &GCController) {
    // SAFETY: as above.
    if let Some(pad) = unsafe { controller.extendedGamepad() } {
        // SAFETY: having nothing to call is allowed.
        unsafe { pad.setValueChangedHandler(std::ptr::null_mut()) };
    }
    let id = id_of(controller);
    TELLING.exec_async(move || {
        tell(Told::Gone(id));
    });
}

fn controller_of(notification: NonNull<NSNotification>) -> Option<Retained<GCController>> {
    // SAFETY: the system's own, for as long as it's telling of it.
    unsafe { notification.as_ref() }.object()?.downcast().ok()
}

pub fn follow() {
    let arrived = RcBlock::new(|notification| {
        controller_of(notification).as_deref().map(came);
    });
    let left = RcBlock::new(|notification| {
        controller_of(notification).as_deref().map(went);
    });
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the names are the system's own, and what it's given is a controller. It goes on for as long as there's an
    // application, so what would end it is let go of.
    unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(GCControllerDidConnectNotification),
            None,
            None,
            &arrived,
        );
        center.addObserverForName_object_queue_usingBlock(
            Some(GCControllerDidDisconnectNotification),
            None,
            None,
            &left,
        );
        GCController::controllers().iter().for_each(|controller| came(&controller));
    }
}
