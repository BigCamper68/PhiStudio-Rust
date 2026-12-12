use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JString, JValue},
};
use std::{
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

pub static WAS_SUSPENDED: AtomicBool = AtomicBool::new(false);
pub static BACK_REQUESTED: AtomicBool = AtomicBool::new(false);
pub(crate) static HARDWARE_KEYBOARD: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_setHardwareKeyboard(
    _: JNIEnv,
    _: JClass,
    available: jni::sys::jboolean,
) {
    HARDWARE_KEYBOARD.store(available != 0, Ordering::Relaxed);
}

pub static DENSITY: AtomicU32 = AtomicU32::new(1_f32.to_bits());
struct Bridge {
    vm: JavaVM,
    class: GlobalRef,
}
static BRIDGE: OnceLock<Bridge> = OnceLock::new();
static DOCUMENT_RESULTS: Mutex<Vec<DocumentResult>> = Mutex::new(Vec::new());
static KEYBOARD_EDITS: Mutex<Vec<KeyboardEdit>> = Mutex::new(Vec::new());

enum KeyboardEdit {
    Text(String),
    Delete { before: i32, after: i32 },
    Submit,
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_queueKeyboardEdit(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
    before: i32,
    after: i32,
) {
    let edit = if text.is_null() {
        KeyboardEdit::Delete { before, after }
    } else {
        let Ok(value) = env.get_string(&text) else {
            return;
        };
        KeyboardEdit::Text(value.into())
    };
    KEYBOARD_EDITS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(edit);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_queueKeyboardSubmit(
    _: JNIEnv,
    _: JClass,
) {
    KEYBOARD_EDITS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(KeyboardEdit::Submit);
}

pub(crate) fn drain_keyboard_edits(mut emit: impl FnMut(egui::Event)) {
    let edits = std::mem::take(&mut *KEYBOARD_EDITS.lock().unwrap_or_else(|e| e.into_inner()));
    for edit in edits {
        match edit {
            KeyboardEdit::Text(text) => {
                let text: String = text.chars().filter(|ch| !ch.is_control()).collect();
                if !text.is_empty() {
                    emit(egui::Event::Text(text));
                }
            }
            KeyboardEdit::Delete { before, after } => {
                for (key, count) in [(egui::Key::Backspace, before), (egui::Key::Delete, after)] {
                    for _ in 0..count {
                        emit_key(key, &mut emit);
                    }
                }
            }
            KeyboardEdit::Submit => emit_key(egui::Key::Enter, &mut emit),
        }
    }
}

fn emit_key(key: egui::Key, emit: &mut impl FnMut(egui::Event)) {
    for pressed in [true, false] {
        emit(egui::Event::Key {
            key,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
    }
}
pub(crate) fn with_bridge<T>(
    f: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let bridge = BRIDGE
        .get()
        .ok_or_else(|| anyhow::anyhow!("Android bridge is not initialized"))?;
    let mut env = bridge.vm.attach_current_thread()?;
    let class: &JClass<'_> = bridge.class.as_obj().into();
    let result = f(&mut env, class);
    if env.exception_check()? {
        let exception = env.exception_occurred()?;
        env.exception_clear()?;
        let message = env
            .call_method(exception, "toString", "()Ljava/lang/String;", &[])?
            .l()?;
        let message = String::from(env.get_string((&message).into())?);
        anyhow::bail!("{message}");
    }
    result
}
pub(crate) fn room_invitation() -> anyhow::Result<String> {
    with_bridge(|env, class| {
        let value = env
            .call_static_method(class, "roomInvitation", "()Ljava/lang/String;", &[])?
            .l()?;
        let text = String::from(env.get_string((&value).into())?);
        env.delete_local_ref(value)?;
        Ok(text)
    })
}

pub struct DocumentResult {
    pub token: u64,
    pub path: Option<PathBuf>,
    pub name: String,
    pub error: Option<String>,
    pub canceled: bool,
}
pub fn document_results() -> Vec<DocumentResult> {
    std::mem::take(&mut *DOCUMENT_RESULTS.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn request_package(token: u64) -> anyhow::Result<()> {
    let bridge = BRIDGE
        .get()
        .ok_or_else(|| anyhow::anyhow!("Android file picker is not initialized"))?;
    let mut env = bridge.vm.attach_current_thread()?;
    let class: &JClass<'_> = bridge.class.as_obj().into();
    let result = env.call_static_method(
        class,
        "requestPackage",
        "(J)V",
        &[JValue::Long(token as i64)],
    );
    if env.exception_check()? {
        env.exception_clear()?;
        anyhow::bail!("Could not open the system file picker");
    }
    result?;
    Ok(())
}

// Miniquad exports JNI_OnLoad and owns the JavaVM used by its callbacks.
// A second definition here would conflict when linking the Android cdylib.

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_setStorageRoot(
    mut env: JNIEnv,
    class: JClass,
    path: JString,
) {
    if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(class)) {
        let _ = BRIDGE.set(Bridge { vm, class });
    }
    let path = match env.get_string(&path) {
        Ok(path) => String::from(path),
        Err(_) => return,
    };
    if let Err(error) = std::env::set_current_dir(&path) {
        let _ = env.throw_new("java/io/IOException", error.to_string());
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_documentResult(
    mut env: JNIEnv,
    _: JClass,
    token: i64,
    status: i32,
    path: JString,
    name: JString,
    error: JString,
) {
    let read = |env: &mut JNIEnv, value: &JString| -> String {
        env.get_string(value).map(String::from).unwrap_or_default()
    };
    let path = read(&mut env, &path);
    let name = read(&mut env, &name);
    let error = read(&mut env, &error);
    DOCUMENT_RESULTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(DocumentResult {
            token: token as u64,
            path: (status == 1 && !path.is_empty()).then(|| PathBuf::from(path)),
            name,
            error: (status < 0).then(|| {
                if error.is_empty() {
                    "Could not access the document".into()
                } else {
                    error
                }
            }),
            canceled: status == 0,
        });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_notifySuspended(_: JNIEnv, _: JClass) {
    crate::video_encoder::cancel();
    phistudio_prpr::suspend_audio();
    WAS_SUSPENDED.store(true, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_notifyBackRequested(
    _: JNIEnv,
    _: JClass,
) {
    BACK_REQUESTED.store(true, Ordering::Release);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_phistudio_rust_MainActivity_setDisplayDensity(
    _: JNIEnv,
    _: JClass,
    density: f32,
) {
    if density.is_finite() && density > 0. {
        DENSITY.store(density.to_bits(), Ordering::Release);
    }
}

pub fn request_export_package(
    path: &std::path::Path,
    name: &str,
    token: u64,
) -> anyhow::Result<()> {
    let bridge = BRIDGE
        .get()
        .ok_or_else(|| anyhow::anyhow!("Android file picker is not initialized"))?;
    let mut env = bridge.vm.attach_current_thread()?;
    let class: &JClass<'_> = bridge.class.as_obj().into();
    let path = env.new_string(path.to_string_lossy())?;
    let name = env.new_string(name)?;
    let result = env.call_static_method(
        class,
        "requestExportPackage",
        "(Ljava/lang/String;Ljava/lang/String;J)V",
        &[
            JValue::Object(&path),
            JValue::Object(&name),
            JValue::Long(token as i64),
        ],
    );
    if env.exception_check()? {
        env.exception_clear()?;
        anyhow::bail!("Could not open the package export picker");
    }
    result?;
    Ok(())
}

pub fn request_export_video(path: &std::path::Path, name: &str, token: u64) -> anyhow::Result<()> {
    with_bridge(|env, class| {
        let path = env.new_string(path.to_string_lossy())?;
        let name = env.new_string(name)?;
        env.call_static_method(
            class,
            "requestExportVideo",
            "(Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                JValue::Object(&path),
                JValue::Object(&name),
                JValue::Long(token as i64),
            ],
        )?;
        Ok(())
    })
}
pub fn request_export_file(path: &std::path::Path, name: &str, token: u64) -> anyhow::Result<()> {
    with_bridge(|env, class| {
        let path = env.new_string(path.to_string_lossy())?;
        let name = env.new_string(name)?;
        env.call_static_method(
            class,
            "requestExportFile",
            "(Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                JValue::Object(&path),
                JValue::Object(&name),
                JValue::Long(token as i64),
            ],
        )?;
        Ok(())
    })
}

pub fn request_media(kind: &str, token: u64) -> anyhow::Result<()> {
    let bridge = BRIDGE
        .get()
        .ok_or_else(|| anyhow::anyhow!("Android file picker is not initialized"))?;
    let mut env = bridge.vm.attach_current_thread()?;
    let class: &JClass<'_> = bridge.class.as_obj().into();
    let kind = env.new_string(kind)?;
    let result = env.call_static_method(
        class,
        "requestMedia",
        "(Ljava/lang/String;J)V",
        &[JValue::Object(&kind), JValue::Long(token as i64)],
    );
    if env.exception_check()? {
        env.exception_clear()?;
        anyhow::bail!("Could not open the media file picker");
    }
    result?;
    Ok(())
}
