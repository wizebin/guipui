use accesskit::TreeUpdate;
use accesskit_android::InjectingAdapter;
use accesskit_android::jni::objects::JObject;
use accesskit_android::jni::{self, JavaVM, jni_sig, jni_str};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::platform::android::ActiveEventLoopExtAndroid;
use winit::window::Window;

use super::asks::Asks;

pub struct Adapter(InjectingAdapter);

impl Adapter {
    pub fn new(event_loop: &dyn ActiveEventLoop, _window: &dyn Window, asks: &Asks) -> Option<Adapter> {
        let app = event_loop.android_app();
        // SAFETY: the activity's own, which lasts as long as the application.
        let machine = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
        let made = machine.attach_current_thread(|env| -> jni::errors::Result<_> {
            // SAFETY: as above.
            let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
            let kind = jni_sig!(jni = jni, "Lcom/google/androidgamesdk/GameActivity$InputEnabledSurfaceView;");
            let view = env.get_field(&activity, jni_str!(jni = jni, "mSurfaceView"), kind)?.l()?;
            Ok(InjectingAdapter::new(env, &view, asks.clone(), asks.clone()))
        });
        made.inspect_err(|why| log::error!("TalkBack can't be told of the window: {why}")).ok().map(Adapter)
    }

    pub fn update_if_active(&mut self, tree: impl FnOnce() -> TreeUpdate) {
        self.0.update_if_active(tree);
    }

    #[expect(clippy::unused_self)]
    pub fn follow(&mut self, _window: &dyn Window, _event: &WindowEvent) {}
}
