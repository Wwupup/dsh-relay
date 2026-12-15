#include <napi/native_api.h>
#include <stdint.h>
#include <stdlib.h>

extern uint8_t relay_pin(const uint8_t *raw, size_t len);
extern uint8_t relay_classify(const uint8_t *raw, size_t len);

// Classify top-level navigations in ArkTS, never expose a proxy to web content.
static napi_value Classify(napi_env env, napi_callback_info info) {
    void *pin = NULL;
    napi_value arg, result;
    size_t argc = 1, len = 0, read = 0;
    uint8_t kind = 0;
    if (napi_get_cb_info(env, info, &argc, &arg, NULL, &pin) == napi_ok && argc == 1 &&
        napi_get_value_string_utf8(env, arg, NULL, 0, &len) == napi_ok && len && len <= 65536) {
        char *buf = malloc(len + 1);
        if (buf && napi_get_value_string_utf8(env, arg, buf, len + 1, &read) == napi_ok && read == len) {
            kind = (pin ? relay_pin : relay_classify)((const uint8_t *)buf, len);
        }
        free(buf);
    }
    return napi_create_uint32(env, kind, &result) == napi_ok ? result : NULL;
}

static napi_value Init(napi_env env, napi_value exports) {
    static int binding;
    napi_value gateway, classify;
    if (napi_create_function(env, "pin", NAPI_AUTO_LENGTH, Classify, &binding, &gateway) != napi_ok ||
        napi_create_function(env, "classify", NAPI_AUTO_LENGTH, Classify, NULL, &classify) != napi_ok ||
        napi_set_named_property(env, exports, "pin", gateway) != napi_ok ||
        napi_set_named_property(env, exports, "classify", classify) != napi_ok) return NULL;
    return exports;
}

static napi_module module = { .nm_version = 1, .nm_register_func = Init, .nm_modname = "relay" };
__attribute__((constructor)) static void Register(void) { napi_module_register(&module); }
