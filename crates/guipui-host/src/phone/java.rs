//! Asking Android for what only its Java side has.

use jni::errors::Error;
use jni::objects::{JObject, JString};
use jni::{Env, JavaVM, jni_sig, jni_str};

/// Runs with the application's context, or gives None and says why in the log.
pub fn ask<Answer>(what: &str, question: impl FnOnce(&mut Env, &JObject) -> Result<Answer, Error>) -> Option<Answer> {
    let known = ndk_context::android_context();
    // SAFETY: android-activity gives both before anything of ours runs, and they last as long as the process.
    let machine = unsafe { JavaVM::from_raw(known.vm().cast()) };
    let asked = machine.attach_current_thread(|env| {
        // SAFETY: a reference of someone else's that's only looked at, and isn't let go of here.
        let context = unsafe { JObject::from_raw(env, known.context().cast()) };
        let answer = question(env, &context);
        // One that's left would end the application at the next call.
        if env.exception_check() {
            env.exception_clear();
        }
        answer
    });
    asked.inspect_err(|why| log::warn!("Android wouldn't {what}: {why}")).ok()
}

/// One of the services that are asked for by name, such as `clipboard`.
pub fn service<'local>(env: &mut Env<'local>, context: &JObject, name: &str) -> Result<JObject<'local>, Error> {
    let name = env.new_string(name)?;
    let signature = jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;");
    env.call_method(context, jni_str!("getSystemService"), signature, &[(&name).into()])?.l()
}

/// What `toString` says of it, or None for null.
pub fn words(env: &mut Env, object: &JObject) -> Result<Option<String>, Error> {
    if object.is_null() {
        return Ok(None);
    }
    let said = env.call_method(object, jni_str!("toString"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    let said = env.cast_local::<JString>(said)?;
    Ok(Some(said.try_to_string(env)?))
}
