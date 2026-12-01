#ifndef OE_CORE_H
#define OE_CORE_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
uint32_t oe_abi_version(void);
int32_t oe_smoke_test(void);
uint64_t oe_create(uint32_t max_slots);
int32_t oe_tick(uint64_t handle, uint64_t delta_us);
uint64_t oe_frame(uint64_t handle);
int32_t oe_destroy(uint64_t handle);
#ifdef __cplusplus
}
#endif
#endif
