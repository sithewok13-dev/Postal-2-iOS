#ifndef P2IOS_H
#define P2IOS_H

#include <stdint.h>

// Implemented in crates/p2ios. The strings hold until the next call of the same function; main
// thread only.
void postal2_ios_main(void);
const char *postal2_ios_missing_files(void);
const char *postal2_ios_missing_content(void);
const char *postal2_ios_start_error(void);

// Implemented in main.m, called by the game.
int p2_ios_take_memory_warning(void);
int p2_ios_take_audio_restart(void);
void p2_ios_memory_mb(uint64_t *used_mb, uint64_t *avail_mb);
void p2_ios_safe_area(float *out);
void p2_ios_buzz(int kind);
const char *p2_ios_build_stamp(void);

#endif /* P2IOS_H */
