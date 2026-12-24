#import <AVFoundation/AVFoundation.h>
#import <UIKit/UIKit.h>
#include <execinfo.h>
#include <fcntl.h>
#include <mach/mach.h>
#include <os/proc.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
#include <unistd.h>
#import "p2ios.h"

static char g_crash_log_path[1024] = {0};
static atomic_int g_memory_warning_flag = 0;

int p2_ios_take_memory_warning(void) {
    return atomic_exchange(&g_memory_warning_flag, 0);
}

// g_audio_lost: iOS stopped the sound. g_audio_restart: the game has to open it again.
static atomic_int g_audio_lost = 0;
static atomic_int g_audio_restart = 0;

int p2_ios_take_audio_restart(void) {
    return atomic_exchange(&g_audio_restart, 0);
}

// "build 12 · Dec 24", from what the build workflow writes into Info.plist.
const char *p2_ios_build_stamp(void) {
    static char stamp[64];
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        static const char *const months[] = { "Jan", "Feb", "Mar", "Apr", "May", "Jun",
                                              "Jul", "Aug", "Sep", "Oct", "Nov", "Dec" };
        NSDictionary *info = NSBundle.mainBundle.infoDictionary;
        NSString *number = info[@"CFBundleVersion"];
        NSString *date = info[@"P2BuildDate"];
        int month = 0, day = 0;
        if (number && date && sscanf(date.UTF8String, "%*d-%d-%d", &month, &day) == 2 && month >= 1 && month <= 12) {
            snprintf(stamp, sizeof(stamp), "build %s · %s %d", number.UTF8String, months[month - 1], day);
        } else {
            snprintf(stamp, sizeof(stamp), "local build");
        }
    });
    return stamp;
}

void p2_ios_memory_mb(uint64_t *used_mb, uint64_t *avail_mb) {
    uint64_t used = 0;
    task_vm_info_data_t vm_info;
    mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
    if (task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&vm_info, &count) == KERN_SUCCESS) {
        used = vm_info.phys_footprint / (1024ULL * 1024ULL);
    }
    uint64_t avail = (uint64_t)os_proc_available_memory() / (1024ULL * 1024ULL);
    if (used_mb) *used_mb = used;
    if (avail_mb) *avail_mb = avail;
}

static _Atomic float g_safe_area[4];

// The window's safe area insets in points: left, right, top, bottom. Called every frame from any
// thread, so it returns the last ones read and asks the main thread to read them again.
void p2_ios_safe_area(float *out) {
    static atomic_uint calls = 0;
    if (atomic_fetch_add(&calls, 1) % 30 == 0) {
        dispatch_async(dispatch_get_main_queue(), ^{
            for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
                if (![scene isKindOfClass:UIWindowScene.class]) continue;
                for (UIWindow *window in ((UIWindowScene *)scene).windows) {
                    if (!window.isKeyWindow) continue;
                    UIEdgeInsets in = window.safeAreaInsets;
                    atomic_store(&g_safe_area[0], (float)in.left);
                    atomic_store(&g_safe_area[1], (float)in.right);
                    atomic_store(&g_safe_area[2], (float)in.top);
                    atomic_store(&g_safe_area[3], (float)in.bottom);
                    return;
                }
            }
        });
    }
    for (int i = 0; i < 4; i++) out[i] = atomic_load(&g_safe_area[i]);
}

// A light tick (0) or a thump (1), from any thread.
void p2_ios_buzz(int kind) {
    dispatch_async(dispatch_get_main_queue(), ^{
        static UISelectionFeedbackGenerator *tick;
        static UIImpactFeedbackGenerator *thump;
        if (!tick) {
            tick = [[UISelectionFeedbackGenerator alloc] init];
            thump = [[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleLight];
        }
        if (kind) [thump impactOccurred];
        else [tick selectionChanged];
    });
}

static void p2_append_line(const char *line) {
    if (g_crash_log_path[0] == '\0' || !line) return;
    int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
    if (fd >= 0) {
        write(fd, line, strlen(line));
        close(fd);
    }
}

static void p2_signal_handler(int sig) {
    if (g_crash_log_path[0] != '\0') {
        int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
        if (fd >= 0) {
            const char *hdr = "\n=== IOS SIGNAL CRASH ===\n";
            write(fd, hdr, strlen(hdr));
            char buf[64];
            int n = snprintf(buf, sizeof(buf), "signal=%d\n", sig);
            if (n > 0) write(fd, buf, (size_t)n);
            void *frames[64];
            int count = backtrace(frames, 64);
            backtrace_symbols_fd(frames, count, fd);
            const char *ftr = "=== END SIGNAL CRASH ===\n";
            write(fd, ftr, strlen(ftr));
            close(fd);
        }
    }
    signal(sig, SIG_DFL);
    raise(sig);
}

static void p2_exception_handler(NSException *ex) {
    if (g_crash_log_path[0] != '\0') {
        NSString *msg = [NSString stringWithFormat:@"\n=== IOS NSEXCEPTION ===\n%@: %@\n%@\n=== END NSEXCEPTION ===\n",
                         ex.name, ex.reason, ex.callStackSymbols];
        int fd = open(g_crash_log_path, O_WRONLY | O_CREAT | O_APPEND, 0644);
        if (fd >= 0) {
            const char *utf8 = msg.UTF8String;
            if (utf8) write(fd, utf8, strlen(utf8));
            close(fd);
        }
    }
}

static BOOL p2_configure_audio_session(void) {
    AVAudioSession *session = [AVAudioSession sharedInstance];
    [session setCategory:AVAudioSessionCategoryPlayback
             withOptions:AVAudioSessionCategoryOptionMixWithOthers
                   error:nil];
    return [session setActive:YES error:nil];
}

static void p2_restart_audio(void) {
    // Refused while a call is still going on: becoming active then tries again. The game only opens
    // its output on a live session, which without one may report no sample rate at all.
    BOOL active = p2_configure_audio_session();
    atomic_store(&g_audio_lost, active ? 0 : 1);
    if (active) atomic_store(&g_audio_restart, 1);
}

// What the running game needs from iOS: the screen kept on, and the sound back after a call, Siri,
// a media server restart or the background, none of which bring it back by themselves.
static void p2_watch_app(void) {
    NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
    NSOperationQueue *mainQueue = [NSOperationQueue mainQueue];
    [center addObserverForName:AVAudioSessionInterruptionNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        NSNumber *type = note.userInfo[AVAudioSessionInterruptionTypeKey];
        if (type.unsignedIntegerValue == AVAudioSessionInterruptionTypeBegan) {
            atomic_store(&g_audio_lost, 1);
        } else {
            p2_restart_audio();
        }
    }];
    [center addObserverForName:AVAudioSessionMediaServicesWereResetNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        p2_restart_audio();
    }];
    [center addObserverForName:UIApplicationDidEnterBackgroundNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        atomic_store(&g_audio_lost, 1);
    }];
    [center addObserverForName:UIApplicationDidBecomeActiveNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        UIApplication.sharedApplication.idleTimerDisabled = YES;
        if (atomic_load(&g_audio_lost)) p2_restart_audio();
    }];
}

// Keeps the last run's log beside the new one.
static void p2_rotate_log(NSString *docs, NSString *name, NSString *previous) {
    NSFileManager *fm = [NSFileManager defaultManager];
    NSString *path = [docs stringByAppendingPathComponent:name];
    NSString *prevPath = [docs stringByAppendingPathComponent:previous];
    if (![fm fileExistsAtPath:path]) return;
    [fm removeItemAtPath:prevPath error:nil];
    [fm moveItemAtPath:path toPath:prevPath error:nil];
}

static void p2_install_crash_handlers(void) {
    signal(SIGPIPE, SIG_IGN);
    p2_configure_audio_session();
    NSArray<NSString *> *paths = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES);
    NSString *docs = paths.firstObject;
    if (docs) {
        p2_rotate_log(docs, @"game_log.txt", @"game_log_prev.txt");
        p2_rotate_log(docs, @"stderr_log.txt", @"stderr_log_prev.txt");
        NSString *logPath = [docs stringByAppendingPathComponent:@"game_log.txt"];
        strncpy(g_crash_log_path, logPath.UTF8String, sizeof(g_crash_log_path) - 1);
        NSString *stderrPath = [docs stringByAppendingPathComponent:@"stderr_log.txt"];
        freopen(stderrPath.UTF8String, "w", stderr);
        setvbuf(stderr, NULL, _IOLBF, 0);
        dup2(fileno(stderr), STDOUT_FILENO);
        setvbuf(stdout, NULL, _IOLBF, 0);
    }
    NSSetUncaughtExceptionHandler(&p2_exception_handler);
    // A stack of its own, or running out of stack could not be logged.
    static char altStack[SIGSTKSZ];
    stack_t alt = { .ss_sp = altStack, .ss_size = sizeof(altStack), .ss_flags = 0 };
    sigaltstack(&alt, NULL);
    struct sigaction action;
    memset(&action, 0, sizeof(action));
    action.sa_handler = p2_signal_handler;
    action.sa_flags = SA_ONSTACK;
    sigemptyset(&action.sa_mask);
    int sigs[] = { SIGABRT, SIGSEGV, SIGBUS, SIGILL, SIGFPE, SIGTRAP };
    for (size_t i = 0; i < sizeof(sigs) / sizeof(sigs[0]); i++) {
        sigaction(sigs[i], &action, NULL);
    }
    [[NSNotificationCenter defaultCenter] addObserverForName:UIApplicationDidReceiveMemoryWarningNotification
                                                      object:nil
                                                       queue:nil
                                                  usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        atomic_store(&g_memory_warning_flag, 1);
        uint64_t used = 0, avail = 0;
        p2_ios_memory_mb(&used, &avail);
        char buf[128];
        snprintf(buf, sizeof(buf), "=== IOS MEMORY WARNING: used=%lluMB avail=%lluMB ===\n",
                 (unsigned long long)used, (unsigned long long)avail);
        p2_append_line(buf);
    }];
    uint64_t used = 0, avail = 0;
    p2_ios_memory_mb(&used, &avail);
    NSString *date = NSBundle.mainBundle.infoDictionary[@"P2BuildDate"];
    char buf[256];
    snprintf(buf, sizeof(buf), "=== IOS LAUNCH: %s (%s) used=%lluMB avail=%lluMB stack=%zuKB ===\n",
             p2_ios_build_stamp(), date ? date.UTF8String : "no date",
             (unsigned long long)used, (unsigned long long)avail,
             pthread_get_stacksize_np(pthread_self()) / 1024);
    p2_append_line(buf);
}

static NSString *p2_documents_dir(void) {
    NSArray<NSString *> *paths = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES);
    return paths.firstObject;
}

static void p2_ensure_placeholder_folder(void) {
    NSString *docs = p2_documents_dir();
    if (!docs) return;
    NSFileManager *fm = [NSFileManager defaultManager];
    NSString *target = [docs stringByAppendingPathComponent:@"Postal2"];
    [fm createDirectoryAtPath:target withIntermediateDirectories:YES attributes:nil error:nil];
    NSString *readme = [target stringByAppendingPathComponent:@"README_PUT_GAME_FILES_HERE.txt"];
    if (![fm fileExistsAtPath:readme]) {
        NSString *text =
            @"Copy your legally owned POSTAL 2 PC/Steam game folder here, or the folders inside it:\n"
            @"  System/\n"
            @"  Maps/\n"
            @"  Textures/\n"
            @"  Sounds/\n"
            @"  StaticMeshes/\n"
            @"  Animations/\n"
            @"  Music/\n"
            @"  KarmaData/\n\n"
            @"Then close and relaunch the Postal 2 app.\n";
        [text writeToFile:readme atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }
}

// Shown when the game files are not all there, or the game could not start with them. The game
// needs UIKit's main loop for itself, so it can only start from here by opening the app again.
@interface SetupAppDelegate : UIResponder <UIApplicationDelegate>
@property (strong, nonatomic) UIWindow *window;
@property (strong, nonatomic) UILabel *status;
@property (strong, nonatomic) UIButton *button;
@property (nonatomic) BOOL buttonCloses;
@end

@implementation SetupAppDelegate

- (BOOL)application:(UIApplication *)application didFinishLaunchingWithOptions:(NSDictionary *)launchOptions {
    p2_ensure_placeholder_folder();

    self.window = [[UIWindow alloc] initWithFrame:[UIScreen mainScreen].bounds];
    UIViewController *vc = [[UIViewController alloc] init];
    vc.view.backgroundColor = [UIColor colorWithRed:0.08 green:0.08 blue:0.10 alpha:1.0];

    UILabel *title = [[UILabel alloc] init];
    title.text = @"POSTAL 2 (iOS Native Port)";
    title.textColor = [UIColor colorWithRed:0.95 green:0.55 blue:0.15 alpha:1.0];
    title.font = [UIFont boldSystemFontOfSize:24.0];
    title.textAlignment = NSTextAlignmentCenter;

    self.status = [[UILabel alloc] init];
    self.status.numberOfLines = 0;
    self.status.font = [UIFont boldSystemFontOfSize:16.0];
    self.status.textAlignment = NSTextAlignmentCenter;

    self.button = [UIButton buttonWithType:UIButtonTypeSystem];
    self.button.titleLabel.font = [UIFont boldSystemFontOfSize:20.0];
    [self.button setTitleColor:UIColor.blackColor forState:UIControlStateNormal];
    self.button.backgroundColor = title.textColor;
    self.button.layer.cornerRadius = 10.0;
    [self.button addTarget:self action:@selector(buttonPressed) forControlEvents:UIControlEventTouchUpInside];

    UILabel *body = [[UILabel alloc] init];
    body.numberOfLines = 0;
    body.textColor = [UIColor colorWithWhite:0.92 alpha:1.0];
    body.font = [UIFont systemFontOfSize:16.0];
    body.textAlignment = NSTextAlignmentCenter;
    body.text =
        @"1. Open the Files app on your iPhone or iPad.\n"
        @"2. Go to On My iPhone / Postal 2 / Postal2.\n"
        @"3. Copy your original PC or Steam POSTAL 2 folder there, or the folders inside it (System, Maps, Textures, Sounds, StaticMeshes, Animations, Music, KarmaData).\n"
        @"4. Wait until everything is copied, then come back here.";

    UIStackView *stack = [[UIStackView alloc] initWithArrangedSubviews:@[title, self.status, self.button, body]];
    stack.translatesAutoresizingMaskIntoConstraints = NO;
    stack.axis = UILayoutConstraintAxisVertical;
    stack.spacing = 18.0;
    stack.alignment = UIStackViewAlignmentCenter;

    UIScrollView *scroll = [[UIScrollView alloc] init];
    scroll.translatesAutoresizingMaskIntoConstraints = NO;
    [scroll addSubview:stack];
    [vc.view addSubview:scroll];
    UILayoutGuide *safe = vc.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [scroll.topAnchor constraintEqualToAnchor:safe.topAnchor],
        [scroll.bottomAnchor constraintEqualToAnchor:safe.bottomAnchor],
        [scroll.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor constant:32.0],
        [scroll.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor constant:-32.0],
        [stack.topAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.topAnchor constant:24.0],
        [stack.bottomAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.bottomAnchor constant:-24.0],
        [stack.leadingAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.leadingAnchor],
        [stack.trailingAnchor constraintEqualToAnchor:scroll.contentLayoutGuide.trailingAnchor],
        [stack.widthAnchor constraintEqualToAnchor:scroll.frameLayoutGuide.widthAnchor],
        [self.button.widthAnchor constraintEqualToConstant:200.0],
        [self.button.heightAnchor constraintEqualToConstant:48.0],
    ]];

    [self checkFiles];
    self.window.rootViewController = vc;
    [self.window makeKeyAndVisible];
    return YES;
}

// Coming back from the Files app.
- (void)applicationDidBecomeActive:(UIApplication *)application {
    [self checkFiles];
}

- (void)checkFiles {
    NSString *missing = @(postal2_ios_missing_files());
    NSString *content = @(postal2_ios_missing_content());
    NSString *error = @(postal2_ios_start_error());
    UIColor *red = [UIColor colorWithRed:1.0 green:0.40 blue:0.35 alpha:1.0];
    if (missing.length > 0) {
        self.status.textColor = red;
        NSString *all = content.length > 0 ? [NSString stringWithFormat:@"%@\n%@", missing, content] : missing;
        self.status.text = [@"Game files not found yet:\n" stringByAppendingString:all];
    } else if (error.length > 0) {
        self.status.textColor = red;
        self.status.text = [NSString stringWithFormat:
            @"The game could not start:\n%@\n\nA file may be incomplete. Copy the game files again, then close this app and open it again.", error];
    } else if (content.length > 0) {
        self.status.textColor = red;
        self.status.text = [@"The game can start, but these folders are not there yet:\n" stringByAppendingString:content];
    } else {
        self.status.textColor = [UIColor colorWithRed:0.45 green:0.90 blue:0.45 alpha:1.0];
        self.status.text = @"Game files found. Once everything is copied, close this app and open it again to play.";
    }
    self.buttonCloses = missing.length == 0;
    [self.button setTitle:(self.buttonCloses ? @"Close App" : @"Check Again") forState:UIControlStateNormal];
}

- (void)buttonPressed {
    if (self.buttonCloses) exit(0);
    [self checkFiles];
}

@end

int main(int argc, char *argv[]) {
    @autoreleasepool {
        // Resolve Bevy's bundled assets from the application bundle on iOS.
        setenv("BEVY_ASSET_ROOT", NSBundle.mainBundle.bundlePath.fileSystemRepresentation, 1);
        p2_install_crash_handlers();
        p2_ensure_placeholder_folder();
        if (postal2_ios_missing_files()[0] == '\0') {
            p2_watch_app();
            postal2_ios_main();
            // It only comes back before UIKit has started, unless a crash unwound all the way here.
            if (UIApplication.sharedApplication != nil) abort();
        }
        return UIApplicationMain(argc, argv, nil, NSStringFromClass([SetupAppDelegate class]));
    }
}
