#ifndef PBOOK_CORE_H
#define PBOOK_CORE_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct PbookDecoder PbookDecoder;
typedef struct { uint8_t *ptr; size_t len; } PbookBytes;
/* Pass a NUL-terminated UTF-8 path. Use each handle on its opening thread.
   NULL handle or NULL byte pointer indicates failure. Retrieve pbook_error on
   the same thread. Free each returned buffer once, including the error text.
   Byte buffers have an explicit length and no trailing NUL. */
PbookDecoder *pbook_open(const char *path);
PbookBytes pbook_detail(const PbookDecoder *handle); /* UTF-8 JSON */
PbookBytes pbook_frame(const PbookDecoder *handle, uint32_t index, int tall, int short_side, int captions); /* JPEG */
PbookBytes pbook_audio(const PbookDecoder *handle, int tall); /* 48 kHz WAV */
PbookBytes pbook_error(void);
void pbook_free(PbookBytes data);
void pbook_close(PbookDecoder *handle);
#ifdef __cplusplus
}
#endif
#endif
