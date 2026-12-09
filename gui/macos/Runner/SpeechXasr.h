// The C interface of rust/speech-xasr (the X-ASR-zh-en offline speech model on ONNX Runtime;
// docs/superpowers/specs/2026-12-08-rapp-xasr-design.md), seen only when the engine is built in: RAPP_SPEECH=xasr,
// the default (gui/Speech.xcconfig passes -DRAPP_SPEECH_XASR to the bridging header).
// Strings returned are UTF-8 and freed with xasr_string_free; a stream is used from one thread at a time.
#ifdef RAPP_SPEECH_XASR
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct XasrModel XasrModel;
typedef struct XasrStream XasrStream;

/// The model's download: "URL\nSIZE\nSHA256" (bytes; lower-case hex).
char *xasr_pack_info(void);
/// Unpacks the downloaded pack into the model directory `dir` and makes it ready to load. NULL on success, else
/// the reason; on failure nothing is left behind (no `dir`.tmp) and an existing `dir` is kept.
char *xasr_unpack(const char *pack, const char *dir);
/// Loads the model directory. NULL on failure, with the reason in *err when err is not NULL.
XasrModel *xasr_load(const char *dir, char **err);
void xasr_model_free(XasrModel *model);
/// Starts a recording; it keeps its own reference to the model. NULL when it cannot.
XasrStream *xasr_stream_new(const XasrModel *model);
/// 16 kHz mono 16-bit samples, decoded as they fill a chunk. False when decoding failed.
bool xasr_push(XasrStream *stream, const int16_t *pcm, size_t n);
/// The text so far, or NULL when it has not changed.
char *xasr_partial(XasrStream *stream);
/// Ends and frees the recording; the final text (NULL only if decoding failed).
char *xasr_finish(XasrStream *stream);
/// Frees a recording without decoding the rest.
void xasr_stream_free(XasrStream *stream);
void xasr_string_free(char *s);
#endif
