/* Dokey Core - C API for platform layers (Swift, Win32, Kotlin/JNI).
 *
 * The library is written in Rust (crates/dokey-capi); this header is its whole
 * public surface. Link libdokey.a / dokey.lib (static) or libdokey.so /
 * libdokey.dylib / dokey.dll (dynamic).
 *
 * An engine is not thread-safe: use it from one thread at a time. Every function
 * accepts a NULL engine and then does nothing (and returns 0).
 *
 * Copyright (c) 2026 Do Huy Toan. All rights reserved. */
#ifndef DOKEY_H
#define DOKEY_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct dokey_engine dokey_engine;

enum { DOKEY_TELEX = 0, DOKEY_VNI = 1 };
enum { DOKEY_UNICODE = 0, DOKEY_UNICODE_COMBINING = 1 };
enum { DOKEY_LANG_VIETNAMESE = 0, DOKEY_LANG_KOREAN = 1 };

typedef struct {
    int method;            /* DOKEY_TELEX or DOKEY_VNI */
    int encoding;          /* DOKEY_UNICODE or DOKEY_UNICODE_COMBINING */
    int modern_tone_style; /* 1: hoà, khoẻ, thuý */
    int check_spelling;    /* 1: keep non-Vietnamese words as typed */
    int quick_telex;       /* 1: cc gg kk nn pp qq tt at a word start -> ch gi kh ng ph qu th */
} dokey_options;

/* Large enough for text shortcuts (macros). */
#define DOKEY_MAX_EDIT 256

typedef struct {
    int backspaces;                  /* characters to delete first */
    int length;                      /* UTF-16 units in text */
    uint16_t text[DOKEY_MAX_EDIT];   /* text to insert */
} dokey_edit;

dokey_engine* dokey_create(const dokey_options* options);
void dokey_set_options(dokey_engine* engine, const dokey_options* options);
/* DOKEY_LANG_VIETNAMESE (default) or DOKEY_LANG_KOREAN (prototype, 2-beolsik:
 * send letter keys by their US/ABC position, "gksrnr" types the word Korea).
 * Korean ignores the Vietnamese options, macros and undo. Starts a new word. */
void dokey_set_language(dokey_engine* engine, int language);
/* Returns 1 if the platform must apply `out` and swallow the key,
 * 0 if the original key should go through unchanged. */
int dokey_key(dokey_engine* engine, uint32_t ch, dokey_edit* out);
void dokey_backspace(dokey_engine* engine);
/* Backspace for platforms that can apply edits. Returns 1 if the platform must
 * swallow the Backspace and apply `out` (which already includes the deletion,
 * e.g. the tone moved back: "hoàn" -> "hòa"); 0 to let the Backspace through.
 * An edit never rewrites the letters that stay, it only moves the tone mark.
 * Backspace right after "word + space" reopens that word for more marks. */
int dokey_backspace_edit(dokey_engine* engine, dokey_edit* out);
/* Undo the marks of the current word (tiếng -> tieesng), e.g. on Esc.
 * Returns 1 and the edit to apply, or 0 when there is nothing to undo. */
int dokey_undo(dokey_engine* engine, dokey_edit* out);
/* Text shortcuts as UTF-8 lines "shortcut=expansion" (or "shortcut:expansion");
 * lines starting with # are comments. NULL or "" turns them off. */
void dokey_set_macros(dokey_engine* engine, const char* utf8_lines);
void dokey_reset(dokey_engine* engine);
void dokey_destroy(dokey_engine* engine);
/* The version of Dokey Core, e.g. "0.6.0". The string is static: do not free it. */
const char* dokey_version(void);

#ifdef __cplusplus
}
#endif

#endif /* DOKEY_H */
