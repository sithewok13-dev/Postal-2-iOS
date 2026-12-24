#import <UIKit/UIKit.h>

// Called by crates/p2game/src/resume.rs around the save made as the app is left, on the main thread.
void p2_ios_background_begin(void);
void p2_ios_background_end(void);

static UIBackgroundTaskIdentifier g_task;
static BOOL g_task_open = NO;

// Asks iOS for time to finish once the app is in the background, so that it isn't stopped half way.
void p2_ios_background_begin(void) {
    if (g_task_open) return;
    g_task = [UIApplication.sharedApplication beginBackgroundTaskWithName:@"save" expirationHandler:^{
        // (called on the main thread; a task still open after this gets the app killed)
        p2_ios_background_end();
    }];
    g_task_open = g_task != UIBackgroundTaskInvalid;
}

void p2_ios_background_end(void) {
    if (!g_task_open) return;
    g_task_open = NO;
    [UIApplication.sharedApplication endBackgroundTask:g_task];
    g_task = UIBackgroundTaskInvalid;
}
