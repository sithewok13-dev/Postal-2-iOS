// The phone's own keyboard for the game: a view nobody sees that takes what is typed, for
// crates/p2game/src/keyboard.rs to read.
#import <UIKit/UIKit.h>
#include <pthread.h>
#include <stdatomic.h>
#include <string.h>

// Up or down, from any thread; what was typed before is dropped.
void p2_ios_keyboard_show(int on);
// 0 once it was put away, by the game or by the phone.
int p2_ios_keyboard_wanted(void);
// How much of the window it covers, from the bottom, in points.
float p2_ios_keyboard_height(void);
// Moves what was typed (UTF-8, not terminated; "\n" for Return, "\b" for backspace) to `out`.
int p2_ios_keyboard_take(char *out, int cap);

static atomic_int g_wanted = 0;
static _Atomic float g_height = 0;

static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;
static char g_typed[4096];
static size_t g_typed_length = 0;

static void p2_keyboard_typed(const char *text) {
    if (!text || !atomic_load(&g_wanted)) return;
    size_t length = strlen(text);
    pthread_mutex_lock(&g_lock);
    if (length <= sizeof(g_typed) - g_typed_length) {
        memcpy(g_typed + g_typed_length, text, length);
        g_typed_length += length;
    }
    pthread_mutex_unlock(&g_lock);
}

int p2_ios_keyboard_take(char *out, int cap) {
    if (!out || cap <= 0) return 0;
    pthread_mutex_lock(&g_lock);
    size_t n = g_typed_length;
    if (n > (size_t)cap) {
        n = (size_t)cap;
        // Not in the middle of a character.
        while (n > 0 && ((unsigned char)g_typed[n] & 0xC0) == 0x80) n--;
    }
    memcpy(out, g_typed, n);
    memmove(g_typed, g_typed + n, g_typed_length - n);
    g_typed_length -= n;
    pthread_mutex_unlock(&g_lock);
    return (int)n;
}

int p2_ios_keyboard_wanted(void) {
    return atomic_load(&g_wanted);
}

float p2_ios_keyboard_height(void) {
    return atomic_load(&g_height);
}

// Plain keys: no corrections, suggestions, capitals or curly quotes, which commands don't want.
@interface P2KeyboardView : UIView <UIKeyInput>
@property (nonatomic) UITextAutocorrectionType autocorrectionType;
@property (nonatomic) UITextAutocapitalizationType autocapitalizationType;
@property (nonatomic) UITextSpellCheckingType spellCheckingType;
@property (nonatomic) UITextSmartQuotesType smartQuotesType;
@property (nonatomic) UITextSmartDashesType smartDashesType;
@property (nonatomic) UITextSmartInsertDeleteType smartInsertDeleteType;
@property (nonatomic) UIKeyboardType keyboardType;
@property (nonatomic) UIKeyboardAppearance keyboardAppearance;
@property (nonatomic) UIReturnKeyType returnKeyType;
@end

@implementation P2KeyboardView

- (instancetype)initWithFrame:(CGRect)frame {
    self = [super initWithFrame:frame];
    if (!self) return nil;
    self.autocorrectionType = UITextAutocorrectionTypeNo;
    self.autocapitalizationType = UITextAutocapitalizationTypeNone;
    self.spellCheckingType = UITextSpellCheckingTypeNo;
    self.smartQuotesType = UITextSmartQuotesTypeNo;
    self.smartDashesType = UITextSmartDashesTypeNo;
    self.smartInsertDeleteType = UITextSmartInsertDeleteTypeNo;
    self.keyboardType = UIKeyboardTypeASCIICapable;
    self.keyboardAppearance = UIKeyboardAppearanceDark;
    self.returnKeyType = UIReturnKeyGo;
    // The iPad's row of shortcuts over the keys.
    self.inputAssistantItem.leadingBarButtonGroups = @[];
    self.inputAssistantItem.trailingBarButtonGroups = @[];
    return self;
}

// Only while the game asks: iOS may offer it the keyboard again after an alert.
- (BOOL)canBecomeFirstResponder {
    return atomic_load(&g_wanted) != 0;
}

- (BOOL)resignFirstResponder {
    BOOL gone = [super resignFirstResponder];
    // Also the iPad's own key for putting the keyboard away.
    if (gone) atomic_store(&g_wanted, 0);
    return gone;
}

// Every touch is the game's, also those with three fingers, which would undo or paste.
- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    (void)point;
    (void)event;
    return nil;
}

- (UIEditingInteractionConfiguration)editingInteractionConfiguration {
    return UIEditingInteractionConfigurationNone;
}

// (or backspace would not be told of)
- (BOOL)hasText {
    return YES;
}

- (void)insertText:(NSString *)text {
    p2_keyboard_typed(text.UTF8String);
}

- (void)deleteBackward {
    p2_keyboard_typed("\b");
}

@end

static UIWindow *p2_keyboard_window(void) {
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        for (UIWindow *window in ((UIWindowScene *)scene).windows) {
            if (window.isKeyWindow) return window;
        }
    }
    return nil;
}

// Main thread only, like all below.
static P2KeyboardView *g_view;

static void p2_keyboard_moved(NSNotification *note) {
    UIWindow *window = g_view.window;
    NSValue *value = note.userInfo[UIKeyboardFrameEndUserInfoKey];
    float height = 0;
    if (window && value) {
        CGRect frame = [window convertRect:value.CGRectValue fromCoordinateSpace:window.screen.coordinateSpace];
        CGFloat bottom = window.bounds.size.height;
        // An iPad's floating one is not at the bottom, and covers nothing that counts.
        if (frame.size.height > 0 && frame.origin.y + frame.size.height >= bottom - 1) {
            height = (float)(bottom - frame.origin.y);
        }
    }
    atomic_store(&g_height, height > 0 ? height : 0);
}

static void p2_keyboard_watch(void) {
    NSNotificationCenter *center = [NSNotificationCenter defaultCenter];
    NSOperationQueue *mainQueue = [NSOperationQueue mainQueue];
    [center addObserverForName:UIKeyboardWillChangeFrameNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        p2_keyboard_moved(note);
    }];
    [center addObserverForName:UIKeyboardWillHideNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        atomic_store(&g_height, 0);
    }];
    // The game pauses on leaving, and closes what the keyboard was up for.
    [center addObserverForName:UIApplicationWillResignActiveNotification
                        object:nil
                         queue:mainQueue
                    usingBlock:^(NSNotification * _Nonnull note) {
        (void)note;
        atomic_store(&g_wanted, 0);
        [g_view resignFirstResponder];
    }];
}

static void p2_keyboard_follow(void) {
    if (!atomic_load(&g_wanted)) {
        if (g_view.isFirstResponder) [g_view resignFirstResponder];
        return;
    }
    UIWindow *window = p2_keyboard_window();
    if (!window) {
        atomic_store(&g_wanted, 0);
        return;
    }
    if (!g_view) {
        g_view = [[P2KeyboardView alloc] initWithFrame:CGRectZero];
        p2_keyboard_watch();
    }
    // In the window rather than the game's view, which would lay itself out anew for it.
    if (g_view.window != window) [window addSubview:g_view];
    if (!g_view.isFirstResponder && ![g_view becomeFirstResponder]) atomic_store(&g_wanted, 0);
}

void p2_ios_keyboard_show(int on) {
    pthread_mutex_lock(&g_lock);
    g_typed_length = 0;
    pthread_mutex_unlock(&g_lock);
    atomic_store(&g_wanted, on ? 1 : 0);
    // (never from inside the game's frame, which UIKit would call back into)
    dispatch_async(dispatch_get_main_queue(), ^{
        p2_keyboard_follow();
    });
}
