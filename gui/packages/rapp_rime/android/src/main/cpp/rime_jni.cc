// JNI bridge to librime for com.rapphub.rapp_rime.RimeNative. Thin: every call maps to one RimeApi call, except
// update(), which reads the commit and the context and returns them as UTF-8 JSON (Kotlin decodes it; JNI's
// "modified UTF-8" cannot carry emoji or CJK extension characters).
#include <jni.h>

#include <atomic>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>

#include "rime_api.h"

// Plugins built into the prebuilt librime. Referencing them keeps their objects (and the static registration
// in each) when the static library is linked.
void rime_require_module_lua();
void rime_require_module_octagram();
void rime_require_module_predict();
void rime_require_module_grammar();

namespace {

RimeApi* api() {
  static RimeApi* a = rime_get_api();
  return a;
}

std::atomic<bool> g_deploy_failed{false};
bool g_setup_done = false;
// Strings the traits point at. librime and glog keep some of these pointers, so they live forever.
std::string g_shared, g_user, g_log, g_dist;
const std::string kAppName = "rime.rapp";

std::string str(JNIEnv* env, jstring s) {
  if (s == nullptr) return {};
  const char* c = env->GetStringUTFChars(s, nullptr);
  std::string r(c);
  env->ReleaseStringUTFChars(s, c);
  return r;
}

jbyteArray bytes(JNIEnv* env, const std::string& s) {
  jbyteArray a = env->NewByteArray(static_cast<jsize>(s.size()));
  env->SetByteArrayRegion(a, 0, static_cast<jsize>(s.size()), reinterpret_cast<const jbyte*>(s.data()));
  return a;
}

void notified(void*, RimeSessionId, const char* type, const char* value) {
  if (type && value && std::strcmp(type, "deploy") == 0 && std::strcmp(value, "failure") == 0) {
    g_deploy_failed = true;
  }
}

// Decodes one UTF-8 sequence starting at s[i]; returns its length (1 for a stray byte).
size_t utf8_len(unsigned char c) {
  if (c < 0x80) return 1;
  if ((c >> 5) == 0x6) return 2;
  if ((c >> 4) == 0xE) return 3;
  if ((c >> 3) == 0x1E) return 4;
  return 1;
}

// UTF-8 byte offset → UTF-16 units (what Dart strings count).
int utf16_offset(const char* s, int bytes) {
  int n = 0;
  int len = static_cast<int>(std::strlen(s));
  if (bytes > len) bytes = len;
  for (int i = 0; i < bytes;) {
    size_t l = utf8_len(static_cast<unsigned char>(s[i]));
    n += l == 4 ? 2 : 1;
    i += static_cast<int>(l);
  }
  return n;
}

void json_str(std::string& out, const char* s) {
  out += '"';
  if (s) {
    for (const char* p = s; *p; ++p) {
      unsigned char c = static_cast<unsigned char>(*p);
      switch (c) {
        case '"': out += "\\\""; break;
        case '\\': out += "\\\\"; break;
        case '\n': out += "\\n"; break;
        case '\r': out += "\\r"; break;
        case '\t': out += "\\t"; break;
        default:
          if (c < 0x20) {
            char buf[8];
            snprintf(buf, sizeof buf, "\\u%04x", c);
            out += buf;
          } else {
            out += static_cast<char>(c);
          }
      }
    }
  }
  out += '"';
}

void json_str(std::string& out, const std::string& s) { json_str(out, s.c_str()); }

// --- natives ---

jstring version(JNIEnv* env, jclass) {
  const char* v = api()->get_version ? api()->get_version() : nullptr;
  return env->NewStringUTF(v ? v : "unknown");
}

// setup (once), notification handler, initialize, start_maintenance(full check). The caller joins next.
void start(JNIEnv* env, jclass, jstring shared, jstring user, jstring log, jstring dist) {
  g_shared = str(env, shared);
  g_user = str(env, user);
  g_log = str(env, log);
  g_dist = str(env, dist);
  RIME_STRUCT(RimeTraits, traits);
  traits.shared_data_dir = g_shared.c_str();
  traits.user_data_dir = g_user.c_str();
  traits.log_dir = g_log.c_str();
  traits.app_name = kAppName.c_str();
  traits.distribution_name = "rApp";
  traits.distribution_code_name = "rapp";
  traits.distribution_version = g_dist.c_str();
  traits.min_log_level = 2;  // errors only
  if (!g_setup_done) {
    // glog keeps app_name and log_dir: copies that are never freed.
    RIME_STRUCT(RimeTraits, once);
    once = traits;
    once.app_name = strdup(kAppName.c_str());
    once.log_dir = strdup(g_log.c_str());
    api()->setup(&once);
    g_setup_done = true;
  }
  api()->set_notification_handler(notified, nullptr);
  g_deploy_failed = false;
  api()->initialize(&traits);
  api()->start_maintenance(True);
}

void join(JNIEnv*, jclass) { api()->join_maintenance_thread(); }

jboolean deployFailed(JNIEnv*, jclass) { return g_deploy_failed ? JNI_TRUE : JNI_FALSE; }

jlong createSession(JNIEnv*, jclass) { return static_cast<jlong>(api()->create_session()); }

void stop(JNIEnv*, jclass, jlong session) {
  if (session != 0) api()->destroy_session(static_cast<RimeSessionId>(session));
  api()->finalize();
}

jboolean processKey(JNIEnv*, jclass, jlong session, jint keysym, jint mask) {
  return api()->process_key(static_cast<RimeSessionId>(session), keysym, mask) ? JNI_TRUE : JNI_FALSE;
}

jbyteArray input(JNIEnv* env, jclass, jlong session) {
  const char* p = api()->get_input(static_cast<RimeSessionId>(session));
  return bytes(env, p ? p : "");
}

jboolean getAscii(JNIEnv*, jclass, jlong session) {
  return api()->get_option(static_cast<RimeSessionId>(session), "ascii_mode") ? JNI_TRUE : JNI_FALSE;
}

void setAscii(JNIEnv*, jclass, jlong session, jboolean on) {
  api()->set_option(static_cast<RimeSessionId>(session), "ascii_mode", on ? True : False);
}

void clear(JNIEnv*, jclass, jlong session) { api()->clear_composition(static_cast<RimeSessionId>(session)); }

void select(JNIEnv*, jclass, jlong session, jint index) {
  api()->select_candidate_on_current_page(static_cast<RimeSessionId>(session), static_cast<size_t>(index));
}

void page(JNIEnv*, jclass, jlong session, jboolean next) {
  api()->change_page(static_cast<RimeSessionId>(session), next ? False : True);
}

// {"commit","preedit","caret","input","ascii","menu":{"rows":[{"index","label","text"}],"cursor","previous","next"}}
// Same fields as the iOS update, without the extra text (Kotlin appends it).
jbyteArray update(JNIEnv* env, jclass, jlong session_id) {
  auto session = static_cast<RimeSessionId>(session_id);
  std::string commit, preedit, rows;
  int caret = 0, cursor = -1;
  bool previous = false, next = false;

  RIME_STRUCT(RimeCommit, c);
  if (api()->get_commit(session, &c)) {
    if (c.text) commit = c.text;
    api()->free_commit(&c);
  }
  RIME_STRUCT(RimeContext, ctx);
  if (api()->get_context(session, &ctx)) {
    if (ctx.composition.preedit) {
      preedit = ctx.composition.preedit;
      caret = utf16_offset(ctx.composition.preedit, ctx.composition.cursor_pos);
    }
    const RimeMenu& menu = ctx.menu;
    const char* keys = menu.select_keys;
    size_t key_at = 0, keys_len = keys ? std::strlen(keys) : 0;
    bool has_labels = RIME_STRUCT_HAS_MEMBER(ctx, ctx.select_labels) && ctx.select_labels;
    for (int i = 0; i < menu.num_candidates; ++i) {
      std::string label;
      if (key_at < keys_len) {
        size_t l = utf8_len(static_cast<unsigned char>(keys[key_at]));
        label.assign(keys + key_at, l);
        key_at += l;
      } else {
        label = std::to_string((i + 1) % 10);
      }
      if (has_labels && ctx.select_labels[i]) label = ctx.select_labels[i];
      const RimeCandidate& cand = menu.candidates[i];
      std::string text = cand.text ? cand.text : "";
      if (cand.comment && *cand.comment) {
        text += ' ';
        text += cand.comment;
      }
      if (!rows.empty()) rows += ',';
      rows += "{\"index\":" + std::to_string(i) + ",\"label\":";
      json_str(rows, label);
      rows += ",\"text\":";
      json_str(rows, text);
      rows += '}';
    }
    cursor = menu.highlighted_candidate_index;
    previous = menu.page_no > 0;
    next = !menu.is_last_page && menu.num_candidates > 0;
    api()->free_context(&ctx);
  }
  const char* in = api()->get_input(session);
  bool ascii = api()->get_option(session, "ascii_mode");

  std::string out = "{\"commit\":";
  json_str(out, commit);
  out += ",\"preedit\":";
  json_str(out, preedit);
  out += ",\"caret\":" + std::to_string(caret) + ",\"input\":";
  json_str(out, in ? in : "");
  out += std::string(",\"ascii\":") + (ascii ? "true" : "false");
  out += ",\"menu\":{\"rows\":[" + rows + "],\"cursor\":" + std::to_string(cursor);
  out += std::string(",\"previous\":") + (previous ? "true" : "false");
  out += std::string(",\"next\":") + (next ? "true" : "false") + "}}";
  return bytes(env, out);
}

const JNINativeMethod kMethods[] = {
    {"version", "()Ljava/lang/String;", reinterpret_cast<void*>(version)},
    {"start", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
     reinterpret_cast<void*>(start)},
    {"join", "()V", reinterpret_cast<void*>(join)},
    {"deployFailed", "()Z", reinterpret_cast<void*>(deployFailed)},
    {"createSession", "()J", reinterpret_cast<void*>(createSession)},
    {"stop", "(J)V", reinterpret_cast<void*>(stop)},
    {"processKey", "(JII)Z", reinterpret_cast<void*>(processKey)},
    {"input", "(J)[B", reinterpret_cast<void*>(input)},
    {"getAscii", "(J)Z", reinterpret_cast<void*>(getAscii)},
    {"setAscii", "(JZ)V", reinterpret_cast<void*>(setAscii)},
    {"clear", "(J)V", reinterpret_cast<void*>(clear)},
    {"select", "(JI)V", reinterpret_cast<void*>(select)},
    {"page", "(JZ)V", reinterpret_cast<void*>(page)},
    {"update", "(J)[B", reinterpret_cast<void*>(update)},
};

}  // namespace

extern "C" JNIEXPORT jint JNI_OnLoad(JavaVM* vm, void*) {
  JNIEnv* env = nullptr;
  if (vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
  jclass cls = env->FindClass("com/rapphub/rapp_rime/RimeNative");
  if (cls == nullptr) return JNI_ERR;
  if (env->RegisterNatives(cls, kMethods, sizeof kMethods / sizeof kMethods[0]) != JNI_OK) return JNI_ERR;
  rime_require_module_lua();
  rime_require_module_octagram();
  rime_require_module_predict();
  rime_require_module_grammar();
  return JNI_VERSION_1_6;
}
