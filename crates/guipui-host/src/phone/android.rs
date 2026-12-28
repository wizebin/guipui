use std::path::PathBuf;

use jni::{jni_sig, jni_str};

use crate::phone::java::{ask, service, words};

pub fn read_text() -> Option<String> {
    ask("read the clipboard", |env, context| {
        let clipboard = service(env, context, "clipboard")?;
        let signature = jni_sig!("()Landroid/content/ClipData;");
        let held = env.call_method(&clipboard, jni_str!("getPrimaryClip"), signature, &[])?.l()?;
        if held.is_null() || env.call_method(&held, jni_str!("getItemCount"), jni_sig!("()I"), &[])?.i()? == 0 {
            return Ok(None);
        }
        let signature = jni_sig!("(I)Landroid/content/ClipData$Item;");
        let item = env.call_method(&held, jni_str!("getItemAt"), signature, &[0.into()])?.l()?;
        let signature = jni_sig!("(Landroid/content/Context;)Ljava/lang/CharSequence;");
        let text = env.call_method(&item, jni_str!("coerceToText"), signature, &[context.into()])?.l()?;
        words(env, &text)
    })
    .flatten()
}

pub fn write_text(text: &str) {
    ask("take what was copied", |env, context| {
        let clipboard = service(env, context, "clipboard")?;
        let (label, text) = (env.new_string("text")?, env.new_string(text)?);
        let signature = jni_sig!("(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;");
        let class = jni_str!("android/content/ClipData");
        let held =
            env.call_static_method(class, jni_str!("newPlainText"), signature, &[(&label).into(), (&text).into()]);
        let held = held?.l()?;
        let signature = jni_sig!("(Landroid/content/ClipData;)V");
        env.call_method(&clipboard, jni_str!("setPrimaryClip"), signature, &[(&held).into()])?.v()
    });
}

pub fn read_files() -> Vec<PathBuf> {
    Vec::new()
}

pub fn read_kind(_kind: &str) -> Option<Vec<u8>> {
    None
}

pub fn write_kinds(text: &str, _kinds: &[(&str, &[u8])]) {
    write_text(text);
}
