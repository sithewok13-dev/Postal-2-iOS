// CAMERA's pictures (crates/p2game/src/camera.rs): compressed, then added to Photos. The first one
// makes iOS ask for the right to add pictures, which is all this app can do there.
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <Photos/Photos.h>
#include <os/proc.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>

int p2_ios_photo_ready(uint64_t bytes);
void p2_ios_photo_save(const uint8_t *pixels, uint32_t width, uint32_t height, int bgra);
int p2_ios_photo_result(void);

// Pictures the game hasn't heard of yet.
static atomic_int g_photo_saved = 0;
static atomic_int g_photo_refused = 0;
static atomic_int g_photo_failed = 0;

// Whether a picture of so many bytes can be taken: 0 yes, 1 the player said no to Photos, 2 no memory.
int p2_ios_photo_ready(uint64_t bytes) {
    PHAuthorizationStatus status = [PHPhotoLibrary authorizationStatusForAccessLevel:PHAccessLevelAddOnly];
    if (status == PHAuthorizationStatusDenied || status == PHAuthorizationStatusRestricted) return 1;
    // The picture is there up to four times: drawn, read back, being compressed, compressed.
    uint64_t room = (uint64_t)os_proc_available_memory();
    if (room > 0 && room < bytes * 4 + 64ULL * 1024 * 1024) return 2; // (0: not known)
    return 0;
}

// What became of one of them: 0 nothing new, 1 saved, 2 refused, 3 failed. One caller only.
int p2_ios_photo_result(void) {
    if (atomic_load(&g_photo_saved) > 0) {
        atomic_fetch_sub(&g_photo_saved, 1);
        return 1;
    }
    if (atomic_load(&g_photo_refused) > 0) {
        atomic_fetch_sub(&g_photo_refused, 1);
        return 2;
    }
    if (atomic_load(&g_photo_failed) > 0) {
        atomic_fetch_sub(&g_photo_failed, 1);
        return 3;
    }
    return 0;
}

// The pixels are only read during the call.
static NSData *p2_photo_png(const uint8_t *pixels, size_t width, size_t height, BOOL bgra) {
    NSMutableData *png = nil;
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGDataProviderRef provider = CGDataProviderCreateWithData(NULL, pixels, width * height * 4, NULL);
    // The fourth byte is no transparency: a photo has none.
    CGBitmapInfo info = bgra ? ((CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little)
                             : ((CGBitmapInfo)kCGImageAlphaNoneSkipLast | kCGBitmapByteOrder32Big);
    CGImageRef image = NULL;
    if (space && provider) {
        image = CGImageCreate(width, height, 8, 32, width * 4, space, info, provider, NULL, false, kCGRenderingIntentDefault);
    }
    if (image) {
        NSMutableData *data = [NSMutableData data];
        CGImageDestinationRef file = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)data, CFSTR("public.png"), 1, NULL);
        if (file) {
            CGImageDestinationAddImage(file, image, NULL);
            if (CGImageDestinationFinalize(file)) png = data;
            CFRelease(file);
        }
        CGImageRelease(image);
    }
    if (provider) CGDataProviderRelease(provider);
    if (space) CGColorSpaceRelease(space);
    return png;
}

static void p2_photo_add(NSData *png) {
    [[PHPhotoLibrary sharedPhotoLibrary] performChanges:^{
        PHAssetCreationRequest *request = [PHAssetCreationRequest creationRequestForAsset];
        [request addResourceWithType:PHAssetResourceTypePhoto data:png options:nil];
    } completionHandler:^(BOOL success, NSError * _Nullable error) {
        if (success) {
            atomic_fetch_add(&g_photo_saved, 1);
        } else {
            NSString *why = error ? error.description : @"no reason given";
            fprintf(stderr, "photo not saved: %s\n", why.UTF8String);
            atomic_fetch_add(&g_photo_failed, 1);
        }
    }];
}

// 4 bytes a pixel, rows without gaps. Compresses the picture before it returns, so it is called on a
// thread of its own; then saves it on its own time.
void p2_ios_photo_save(const uint8_t *pixels, uint32_t width, uint32_t height, int bgra) {
    @autoreleasepool {
        NSData *png = (pixels && width > 0 && height > 0) ? p2_photo_png(pixels, width, height, bgra != 0) : nil;
        if (!png) {
            fprintf(stderr, "photo not saved: could not compress %ux%u\n", width, height);
            atomic_fetch_add(&g_photo_failed, 1);
            return;
        }
        // Shows iOS's question the first time; after that it answers at once.
        dispatch_async(dispatch_get_main_queue(), ^{
            [PHPhotoLibrary requestAuthorizationForAccessLevel:PHAccessLevelAddOnly handler:^(PHAuthorizationStatus status) {
                if (status == PHAuthorizationStatusAuthorized || status == PHAuthorizationStatusLimited) {
                    p2_photo_add(png);
                } else {
                    atomic_fetch_add(&g_photo_refused, 1);
                }
            }];
        });
    }
}
