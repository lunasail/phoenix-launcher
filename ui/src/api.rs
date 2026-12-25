//! Talks to the Windows side.
use serde::{de::DeserializeOwned, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"], js_name = invoke, catch)]
    async fn invoke(cmd: &str, args: JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen, catch)]
    async fn tauri_listen(name: &str, cb: &JsValue) -> Result<JsValue, JsValue>;
}

pub async fn call<T: DeserializeOwned>(cmd: &str, args: impl Serialize) -> Result<T, String> {
    let a = args.serialize(&serde_wasm_bindgen::Serializer::json_compatible()).map_err(|e| e.to_string())?;
    let r = invoke(cmd, a).await.map_err(|e| e.as_string().unwrap_or("Something went wrong.".into()))?;
    serde_wasm_bindgen::from_value(r).map_err(|e| e.to_string())
}

/// Fire and forget, for things that answer through the "changed" event.
pub fn send(cmd: &'static str, args: impl Serialize + 'static) {
    wasm_bindgen_futures::spawn_local(async move {
        let _ = call::<()>(cmd, args).await;
    });
}

pub fn listen(name: &'static str, mut f: impl FnMut(JsValue) + 'static) {
    let cb = Closure::<dyn FnMut(JsValue)>::new(move |e: JsValue| f(js_sys::Reflect::get(&e, &"payload".into()).unwrap_or(JsValue::NULL)));
    wasm_bindgen_futures::spawn_local(async move {
        let _ = tauri_listen(name, cb.as_ref()).await;
        cb.forget();
    });
}

#[derive(Serialize)]
pub struct None_ {}
#[derive(Serialize)]
pub struct Url {
    pub url: String,
}
#[derive(Serialize)]
pub struct Id {
    pub id: String,
}
#[derive(Serialize)]
pub struct SteamId {
    #[serde(rename = "steamId")]
    pub steam_id: u32,
}
