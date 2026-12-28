// What guipui has for Swift. Guipui.swift is how to use it.
#import <stdbool.h>
#import <stddef.h>
#import <stdint.h>

void guipui_main(void);
void guipui_hear_calls(void (*_Nonnull hearer)(uint64_t call, const uint8_t *_Nullable name, size_t name_length,
                                               const uint8_t *_Nullable data, size_t length));
void guipui_answer(uint64_t call, uint8_t state, const uint8_t *_Nullable data, size_t length);
void guipui_tell(const char *_Nonnull name, const uint8_t *_Nullable data, size_t length);
