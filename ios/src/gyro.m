// The motion sensor for GYRO, and the rate asked of the screen for FPS. What the samples mean is
// worked out in crates/p2game/src/gyro.rs, which declares and calls the functions here.
#import <CoreMotion/CoreMotion.h>
#import <QuartzCore/QuartzCore.h>
#import <UIKit/UIKit.h>
#include <os/lock.h>
#include <stdatomic.h>
#include <string.h>

int p2_ios_gyro_read(int run, double *samples, int max, int *side);
int p2_ios_display_wait(int fps);
int p2_ios_display_rate(int *low_power);

// ------------------------------------------------------------------------------- motion sensor

#define P2_GYRO_HZ 100.0
// Rotation rate x, y, z (rad/s), gravity x, y, z, and the time (s), in the phone's own axes.
#define P2_GYRO_VALUES 7
// (0.64 s of them)
#define P2_GYRO_KEPT 64

static os_unfair_lock g_gyro_lock = OS_UNFAIR_LOCK_INIT;
// Under the lock: the samples come in on their own queue.
static double g_gyro_kept[P2_GYRO_KEPT][P2_GYRO_VALUES];
static int g_gyro_count = 0;
static atomic_int g_gyro_refused = 0;

// Main thread only.
static CMMotionManager *g_motion;
static NSOperationQueue *g_motion_queue;
static BOOL g_gyro_running = NO;

static void p2_gyro_keep(const double *sample) {
    os_unfair_lock_lock(&g_gyro_lock);
    if (g_gyro_count == P2_GYRO_KEPT) {
        // Nobody took them for a while: the oldest goes.
        memmove(g_gyro_kept[0], g_gyro_kept[1], sizeof(g_gyro_kept) - sizeof(g_gyro_kept[0]));
        g_gyro_count--;
    }
    memcpy(g_gyro_kept[g_gyro_count], sample, sizeof(g_gyro_kept[0]));
    g_gyro_count++;
    os_unfair_lock_unlock(&g_gyro_lock);
}

static BOOL p2_gyro_is_refusal(NSError *error) {
    if (![error.domain isEqualToString:CMErrorDomain]) return NO;
    return error.code == CMErrorNotAuthorized || error.code == CMErrorNotEntitled
        || error.code == CMErrorMotionActivityNotAuthorized || error.code == CMErrorMotionActivityNotEntitled;
}

static void p2_gyro_run(BOOL run) {
    if (run == g_gyro_running) return;
    g_gyro_running = run;
    if (!run) {
        [g_motion stopDeviceMotionUpdates];
        return;
    }
    os_unfair_lock_lock(&g_gyro_lock);
    g_gyro_count = 0;
    os_unfair_lock_unlock(&g_gyro_lock);
    g_motion.deviceMotionUpdateInterval = 1.0 / P2_GYRO_HZ;
    // The reference frame that needs no compass: where the phone points isn't used.
    [g_motion startDeviceMotionUpdatesUsingReferenceFrame:CMAttitudeReferenceFrameXArbitraryZVertical
                                                  toQueue:g_motion_queue
                                              withHandler:^(CMDeviceMotion *motion, NSError *error) {
        if (error && p2_gyro_is_refusal(error)) atomic_store(&g_gyro_refused, 1);
        if (!motion || error) return;
        CMRotationRate w = motion.rotationRate;
        CMAcceleration g = motion.gravity;
        const double sample[P2_GYRO_VALUES] = { w.x, w.y, w.z, g.x, g.y, g.z, motion.timestamp };
        p2_gyro_keep(sample);
    }];
}

// 1 or -1 for the two landscape ways the screen can be turned, 0 while the app is not in front.
static int p2_gyro_side(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (scene.activationState != UISceneActivationStateForegroundActive) continue;
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        UIInterfaceOrientation way = ((UIWindowScene *)scene).interfaceOrientation;
        if (way == UIInterfaceOrientationLandscapeLeft) return 1;
        if (way == UIInterfaceOrientationLandscapeRight) return -1;
    }
    return 0;
}

// Once a frame, on the main thread. Runs the sensor (only while the app is in front) or stops it,
// and hands over the samples since the last call. The result is how many, or -1 if there is no
// sensor or it may not be used.
int p2_ios_gyro_read(int run, double *samples, int max, int *side) {
    *side = 0;
    // Nothing is set up until GYRO is first on.
    if (!NSThread.isMainThread || (!run && !g_motion)) return 0;
    if (!g_motion) {
        g_motion = [[CMMotionManager alloc] init];
        g_motion_queue = [[NSOperationQueue alloc] init];
        g_motion_queue.maxConcurrentOperationCount = 1;
        g_motion_queue.qualityOfService = NSQualityOfServiceUserInteractive;
        // The game's frames may stop before one of them can turn it off.
        [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationWillResignActiveNotification
                                                          object:nil
                                                           queue:[NSOperationQueue mainQueue]
                                                      usingBlock:^(NSNotification *note) {
            (void)note;
            p2_gyro_run(NO);
        }];
    }
    if (!run) {
        p2_gyro_run(NO);
        return 0;
    }
    if (!g_motion.deviceMotionAvailable || atomic_load(&g_gyro_refused)) {
        p2_gyro_run(NO);
        return -1;
    }
    *side = p2_gyro_side();
    p2_gyro_run(*side != 0);
    if (!g_gyro_running) return 0;
    os_unfair_lock_lock(&g_gyro_lock);
    int count = g_gyro_count < max ? g_gyro_count : max;
    // (the latest ones, if there is not room for all)
    memcpy(samples, g_gyro_kept[g_gyro_count - count], (size_t)count * sizeof(g_gyro_kept[0]));
    g_gyro_count = 0;
    os_unfair_lock_unlock(&g_gyro_lock);
    return count;
}

// -------------------------------------------------------------------------------- screen's rate

static atomic_int g_display_fps = 60;
static atomic_int g_display_rate = 0;
// A tick no frame has started on yet.
static atomic_int g_display_ticked = 0;
static dispatch_semaphore_t g_display_tick;

// Asks the screen for the rate (a ProMotion screen gives an app 60 unless it asks, and Info.plist's
// CADisableMinimumFrameDurationOnPhone lets it ask for 120), and tells the game of each refresh.
// It has a thread of its own: the main one is the game's, which waits for the refresh.
@interface P2Display : NSObject
@end

@implementation P2Display {
    int _asked;
    // For the log: the rate it really runs at, once after each change. Negative: counted.
    int _ticks;
    CFTimeInterval _start;
    CFTimeInterval _last;
}

- (void)tick:(CADisplayLink *)link {
    int fps = atomic_load(&g_display_fps);
    if (fps != _asked) {
        _asked = fps;
        link.preferredFrameRateRange = CAFrameRateRangeMake(fps > 60 ? 80.0f : 60.0f, (float)fps, (float)fps);
        _ticks = 0;
        _start = 0.0;
    }
    // (one at most is kept, so a slow frame is not followed by a rush of them)
    if (!atomic_exchange(&g_display_ticked, 1)) dispatch_semaphore_signal(g_display_tick);
    if (_ticks < 0) return;
    CFTimeInterval now = link.timestamp;
    if (_start == 0.0 || now - _last > 0.5) {
        _start = now;
        _ticks = 0;
    } else {
        _ticks++;
    }
    _last = now;
    if (now - _start >= 5.0) {
        atomic_store(&g_display_rate, (int)(_ticks / (now - _start) + 0.5));
        _ticks = -1;
    }
}

@end

// Waits for the screen's next refresh, or not at all if there was one since the last call. 0 if the
// screen doesn't tell (later calls then only look whether it does again).
int p2_ios_display_wait(int fps) {
    static dispatch_once_t once;
    static BOOL telling = YES;
    atomic_store(&g_display_fps, fps);
    dispatch_once(&once, ^{
        g_display_tick = dispatch_semaphore_create(0);
        NSThread *thread = [[NSThread alloc] initWithBlock:^{
            @autoreleasepool {
                CADisplayLink *link = [CADisplayLink displayLinkWithTarget:[[P2Display alloc] init] selector:@selector(tick:)];
                [link addToRunLoop:[NSRunLoop currentRunLoop] forMode:NSRunLoopCommonModes];
            }
            [[NSRunLoop currentRunLoop] run];
        }];
        thread.name = @"display";
        thread.qualityOfService = NSQualityOfServiceUserInteractive;
        [thread start];
    });
    dispatch_time_t until = telling ? dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC) : DISPATCH_TIME_NOW;
    telling = dispatch_semaphore_wait(g_display_tick, until) == 0;
    if (telling) atomic_store(&g_display_ticked, 0);
    return telling;
}

// The rate the screen was found to run at, once after each change of what was asked; else 0.
int p2_ios_display_rate(int *low_power) {
    int rate = atomic_exchange(&g_display_rate, 0);
    *low_power = rate != 0 && NSProcessInfo.processInfo.lowPowerModeEnabled;
    return rate;
}
