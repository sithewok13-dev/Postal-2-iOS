// The game controller for crates/p2game/src/pad.rs: what it holds now, once a frame.
#import <Foundation/Foundation.h>
#import <GameController/GameController.h>
#import <UIKit/UIKit.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

// The same as `State` in pad.rs.
typedef struct {
    int32_t connected;
    int32_t active;
    int32_t playstation;
    uint32_t buttons;
    float left[2];
    float right[2];
    float triggers[2];
} P2Pad;

void p2_ios_pad(P2Pad *out);
void p2_ios_pad_name(char *out, int32_t size);

// The app is in front. Leaving it, a controller can stay as it was held: nothing counts then.
static atomic_int g_pad_active = 1;
// Buttons pressed since the last look, so a tap shorter than a frame still counts.
static atomic_uint g_pad_pressed = 0;

static void p2_pad_watch_app(void) {
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
        [center addObserverForName:UIApplicationWillResignActiveNotification
                            object:nil
                             queue:nil
                        usingBlock:^(NSNotification * _Nonnull note) {
            (void)note;
            atomic_store(&g_pad_active, 0);
        }];
        [center addObserverForName:UIApplicationDidBecomeActiveNotification
                            object:nil
                             queue:nil
                        usingBlock:^(NSNotification * _Nonnull note) {
            (void)note;
            atomic_store(&g_pad_pressed, 0);
            atomic_store(&g_pad_active, 1);
        }];
    });
}

// The one used last, if it is still there, else the first.
static GCController *p2_pad_find(void) {
    NSArray<GCController *> *all = GCController.controllers;
    GCController *current = GCController.current;
    if (current.extendedGamepad && [all containsObject:current]) return current;
    for (GCController *c in all) {
        if (c.extendedGamepad) return c;
    }
    return nil;
}

// In the order of `Btn` in pad.rs. (Not every controller has the stick clicks and View.)
static uint32_t p2_pad_buttons(GCExtendedGamepad *g) {
    uint32_t b = 0;
    if (g.buttonA.isPressed) b |= 1u << 0;
    if (g.buttonB.isPressed) b |= 1u << 1;
    if (g.buttonX.isPressed) b |= 1u << 2;
    if (g.buttonY.isPressed) b |= 1u << 3;
    if (g.leftShoulder.isPressed) b |= 1u << 4;
    if (g.rightShoulder.isPressed) b |= 1u << 5;
    if (g.dpad.up.isPressed) b |= 1u << 6;
    if (g.dpad.down.isPressed) b |= 1u << 7;
    if (g.dpad.left.isPressed) b |= 1u << 8;
    if (g.dpad.right.isPressed) b |= 1u << 9;
    if (g.leftThumbstickButton.isPressed) b |= 1u << 10;
    if (g.rightThumbstickButton.isPressed) b |= 1u << 11;
    if (g.buttonOptions.isPressed) b |= 1u << 12;
    if (g.buttonMenu.isPressed) b |= 1u << 13;
    return b;
}

void p2_ios_pad(P2Pad *out) {
    memset(out, 0, sizeof(*out));
    p2_pad_watch_app();
    @autoreleasepool {
        static __weak GCExtendedGamepad *known;
        GCController *pad = p2_pad_find();
        GCExtendedGamepad *g = pad.extendedGamepad;
        if (!g) {
            atomic_store(&g_pad_pressed, 0);
            return;
        }
        if (g != known) {
            known = g;
            atomic_store(&g_pad_pressed, 0);
            // Held, these are iOS's own for screenshots and recording: here they are the game's.
            g.buttonMenu.preferredSystemGestureState = GCSystemGestureStateDisabled;
            g.buttonOptions.preferredSystemGestureState = GCSystemGestureStateDisabled;
            g.valueChangedHandler = ^(GCExtendedGamepad *gamepad, GCControllerElement *element) {
                (void)element;
                atomic_fetch_or(&g_pad_pressed, p2_pad_buttons(gamepad));
            };
        }
        out->connected = 1;
        out->playstation = [pad.productCategory hasPrefix:@"Dual"] ? 1 : 0; // DualShock 4, DualSense
        uint32_t pressed = atomic_exchange(&g_pad_pressed, 0);
        if (!atomic_load(&g_pad_active)) return;
        out->active = 1;
        out->buttons = pressed | p2_pad_buttons(g);
        out->left[0] = g.leftThumbstick.xAxis.value;
        out->left[1] = g.leftThumbstick.yAxis.value;
        out->right[0] = g.rightThumbstick.xAxis.value;
        out->right[1] = g.rightThumbstick.yAxis.value;
        out->triggers[0] = g.leftTrigger.value;
        out->triggers[1] = g.rightTrigger.value;
    }
}

void p2_ios_pad_name(char *out, int32_t size) {
    if (size <= 0) return;
    @autoreleasepool {
        const char *name = p2_pad_find().vendorName.UTF8String;
        snprintf(out, (size_t)size, "%s", name ? name : "");
    }
}
