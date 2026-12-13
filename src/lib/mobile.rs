//! Android JNI bridge. Only the session token is persisted by the VPN service.
use crate::classroom::api::Client;
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use std::io;
use zeroize::Zeroizing;

const SERVER: &str = match option_env!("EASYTIER_MOBILE_API") {
    Some(address) => address,
    None => "https://ecohydro.top:8443",
};

fn request(operation: &str, value: &str, argument: &str) -> io::Result<String> {
    let client = Client::new(SERVER)?;
    match operation {
        "login" => Ok(client.mobile_login(value, argument)?.to_string()),
        // The shared client accepts only 32-digit hexadecimal network IDs.
        "list" => Ok(client.list(value)?.join("\n")),
        "profile" => client.teach(argument, value)?.mobile_profile(),
        "check" => {
            if !client.list(value)?.iter().any(|code| code == argument) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "组网已关闭或无权访问",
                ));
            }
            Ok(String::new())
        }
        "logout" => client.logout(value).map(|()| String::new()),
        _ => Err(io::Error::other("未知操作")),
    }
}

fn string(env: &mut JNIEnv, input: &JString) -> io::Result<Zeroizing<String>> {
    let value = env.get_string(input).map_err(|_| io::Error::other("无效的输入"))?;
    Ok(Zeroizing::new(value.into()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_kongdd_easytier_NetworkApi_request(
    mut env: JNIEnv,
    _class: JClass,
    operation: JString,
    value: JString,
    argument: JString,
) -> jstring {
    let result = (|| {
        let op = string(&mut env, &operation)?;
        let value = string(&mut env, &value)?;
        let argument = string(&mut env, &argument)?;
        request(&op, &value, &argument)
    })();
    match result {
        Ok(output) => env
            .new_string(Zeroizing::new(output).as_str())
            .map_or(std::ptr::null_mut(), |s| s.into_raw()),
        Err(error) => {
            let class = match error.kind() {
                io::ErrorKind::PermissionDenied => "java/lang/SecurityException",
                io::ErrorKind::NotFound => "java/io/FileNotFoundException",
                _ => "java/io/IOException",
            };
            let _ = env.throw_new(class, error.to_string());
            std::ptr::null_mut()
        }
    }
}
