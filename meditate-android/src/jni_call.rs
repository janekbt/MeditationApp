//! The one way the bridges call into Java.
//!
//! Every bridge calls Kotlin through [`call`] with a method from
//! `crate::kotlin`'s table; it loads (and keeps) the class, builds the
//! arguments and logs each failure in one place. All JNI work runs through
//! [`with_env`], which handles the two things a bridge on the
//! long-lived UI thread must never forget:
//!
//! - **Pending exceptions.** A Java call that throws leaves the
//!   exception pending; the next JNI call on this thread (any bridge,
//!   or Slint's own) would then run with it: an abort in a debuggable
//!   build, undefined behaviour in release. jni's
//!   `attach_current_thread` clears it and returns it, stack trace
//!   included, as `CaughtJavaException`. One already pending before
//!   the call is put back as it was, not hidden.
//! - **Local references.** The UI thread is attached for the life of
//!   the process, so local refs (the class loader, strings, the
//!   class) are never freed by a detach. `attach_current_thread` runs
//!   the call in its own local frame, which frees them on return.
//!
//! The closure gets the env and the activity (the `Context` every
//! Kotlin helper takes). It must return plain Rust values: Java
//! objects made inside it die with the frame.

#![cfg(target_os = "android")]

use std::sync::Mutex;

use android_activity::AndroidApp;
use jni::objects::{Global, JClass, JFloatArray, JIntArray, JObject, JObjectArray, JString, JValue, JValueOwned};
use jni::{Env, JavaVM};

use crate::kotlin::Method;

pub fn with_env<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut Env, &JObject) -> Result<T, jni::errors::Error>,
) -> Result<T, jni::errors::Error> {
    // SAFETY: `vm_as_ptr` is the JavaVM android-activity received at
    // process start and stays valid for the process lifetime.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: android-activity holds a global ref to the activity
        // for as long as the AndroidApp lives.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        f(env, &activity)
    })
}

/// One argument of a Kotlin call. `Ctx` is the activity, passed as
/// the `Context` (or `Activity`) the helpers take first.
pub enum Arg<'a> {
    Ctx,
    Str(&'a str),
    /// A `String?`: None is null.
    OptStr(Option<&'a str>),
    Int(i32),
    Long(i64),
    Bool(bool),
    Floats(&'a [f32]),
    Shorts(&'a [i16]),
    Ints(&'a [i32]),
    Longs(&'a [i64]),
    Strs(&'a [&'a str]),
}

/// What a Kotlin method returns, read into Rust before its frame ends.
pub trait Ret: Sized {
    fn read(env: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error>;
}

impl Ret for () {
    fn read(_: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.v()
    }
}

impl Ret for bool {
    fn read(_: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.z()
    }
}

impl Ret for i32 {
    fn read(_: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.i()
    }
}

impl Ret for i64 {
    fn read(_: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.j()
    }
}

/// A Kotlin `String?`: null is None.
impl Ret for Option<String> {
    fn read(env: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        let object = value.l()?;
        if object.is_null() {
            return Ok(None);
        }
        Ok(Some(env.cast_local::<JString>(object)?.try_to_string(env)?))
    }
}

impl Ret for Vec<f32> {
    fn read(env: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        let array = env.cast_local::<JFloatArray>(value.l()?)?;
        let mut out = vec![0.0; array.len(env)?];
        array.get_region(env, 0, &mut out)?;
        Ok(out)
    }
}

impl Ret for Vec<i32> {
    fn read(env: &mut Env, value: JValueOwned) -> Result<Self, jni::errors::Error> {
        let array = env.cast_local::<JIntArray>(value.l()?)?;
        let mut out = vec![0; array.len(env)?];
        array.get_region(env, 0, &mut out)?;
        Ok(out)
    }
}

/// Call Kotlin's static `m` with `args`; None (logged) when it
/// fails: the class or method is missing, or it threw.
pub fn call<T: Ret>(app: &AndroidApp, m: &Method, args: &[Arg]) -> Option<T> {
    let result = with_env(app, |env, activity| {
        // None stands for the activity, which is borrowed as it is.
        let mut values = Vec::with_capacity(args.len());
        for arg in args {
            let value = match *arg {
                Arg::Ctx => {
                    values.push(None);
                    continue;
                }
                Arg::Str(s) | Arg::OptStr(Some(s)) => JValueOwned::Object(env.new_string(s)?.into()),
                Arg::OptStr(None) => JValueOwned::Object(JObject::null()),
                Arg::Int(i) => JValueOwned::Int(i),
                Arg::Long(l) => JValueOwned::Long(l),
                Arg::Bool(b) => JValueOwned::Bool(b),
                Arg::Floats(a) => {
                    let array = env.new_float_array(a.len())?;
                    array.set_region(env, 0, a)?;
                    JValueOwned::Object(array.into())
                }
                Arg::Shorts(a) => {
                    let array = env.new_short_array(a.len())?;
                    array.set_region(env, 0, a)?;
                    JValueOwned::Object(array.into())
                }
                Arg::Ints(a) => {
                    let array = env.new_int_array(a.len())?;
                    array.set_region(env, 0, a)?;
                    JValueOwned::Object(array.into())
                }
                Arg::Longs(a) => {
                    let array = env.new_long_array(a.len())?;
                    array.set_region(env, 0, a)?;
                    JValueOwned::Object(array.into())
                }
                Arg::Strs(a) => {
                    let array = JObjectArray::<JString>::new(env, a.len(), JString::null())?;
                    for (i, s) in a.iter().enumerate() {
                        let js = env.new_string(s)?;
                        array.set_element(env, i, &js)?;
                    }
                    JValueOwned::Object(array.into())
                }
            };
            values.push(Some(value));
        }
        let jargs: Vec<JValue> = values.iter().map(|v| v.as_ref().map_or(JValue::Object(activity), JValueOwned::borrow)).collect();
        let class = class(env, activity, m.class)?;
        let value = env.call_static_method(&class, m.jni.0, &m.jni.1, &jargs)?;
        T::read(env, value)
    });
    result
        .map_err(|e| {
            let class = m.class.rsplit('.').next().unwrap_or(m.class);
            meditate_core::log("jni", &format!("{class}.{} FAILED: {e}", m.name));
        })
        .ok()
}

/// `call` for a Kotlin `String?`: None when it fails or returns null.
pub fn call_str(app: &AndroidApp, m: &Method, args: &[Arg]) -> Option<String> {
    call::<Option<String>>(app, m, args).flatten()
}

/// Rust functions Kotlin calls (`external fun`), registered on their
/// classes once the activity runs: NativeActivity loads this library
/// with `dlopen`, so the JVM never looks up `Java_…` symbols in it.
/// Again after a recreate, which is harmless.
pub fn register_natives(app: &AndroidApp) {
    let _ = with_env(app, |env, activity| {
        // One by one, so one that fails leaves the others working.
        for (m, fn_ptr) in crate::kotlin::natives() {
            // SAFETY: `natives()` pairs each method with the Rust function
            // written for its signature (`kotlin.rs`).
            let method = unsafe { jni::NativeMethod::from_raw_parts(m.jni.0, m.jni.1.sig(), fn_ptr) };
            // SAFETY: as above, the pointer matches the signature.
            let result = class(env, activity, m.class).and_then(|class| unsafe { env.register_native_methods(&class, &[method]) });
            if let Err(e) = result {
                // Cleared before the next, or every later call would see it.
                env.exception_clear();
                meditate_core::log("jni", &format!("register {} FAILED: {e}", m.name));
            }
        }
        Ok(())
    });
}

/// The app class `dotted`, loaded once through the activity's class
/// loader: `FindClass` on a native-attached thread only sees system
/// classes. Kept as a global ref, so it outlives the frame and the
/// activity; handed out as a local one.
fn class<'local>(env: &mut Env<'local>, activity: &JObject, dotted: &'static str) -> Result<JClass<'local>, jni::errors::Error> {
    static CLASSES: Mutex<Vec<(&str, Global<JClass<'static>>)>> = Mutex::new(Vec::new());
    let mut classes = CLASSES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, class)) = classes.iter().find(|(name, _)| *name == dotted) {
        return env.new_local_ref(class);
    }
    let loader = env.call_method(activity, jni::jni_str!("getClassLoader"), jni::jni_sig!("()Ljava/lang/ClassLoader;"), &[])?.l()?;
    let name = env.new_string(dotted)?;
    let class = env
        .call_method(&loader, jni::jni_str!("loadClass"), jni::jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"), &[(&name).into()])?
        .l()?;
    let class = env.cast_local::<JClass>(class)?;
    classes.push((dotted, env.new_global_ref(&class)?));
    Ok(class)
}
