#import <UIKit/UIKit.h>
#import <AVFoundation/AVFoundation.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

extern void xmedia_main(void);
extern void xmedia_selected(const char *path, const char *error);
extern void xmedia_font_selected(const char *path, const char *error);
extern void xmedia_folder_selected(const char *path, const char *error);

// Keep security scopes alive while the native media services open files by path.
static NSMutableDictionary<NSString *, NSURL *> *activeFolders;
static void rememberFolder(NSURL *folder) {
    if (!activeFolders) activeFolders = [NSMutableDictionary new];
    if (activeFolders[folder.path]) [folder stopAccessingSecurityScopedResource];
    else activeFolders[folder.path] = folder;
}

bool xmedia_restore_folder(const char *path) {
    NSString *dir = [NSString stringWithUTF8String:path];
    NSUserDefaults *prefs = NSUserDefaults.standardUserDefaults;
    while (dir.length > 1) {
        NSString *key = [@"xmedia.folder." stringByAppendingString:dir];
        NSData *bookmark = [prefs dataForKey:key];
        if (bookmark) {
            BOOL stale = NO;
            NSURL *folder = [NSURL URLByResolvingBookmarkData:bookmark options:NSURLBookmarkResolutionWithoutUI
                relativeToURL:nil bookmarkDataIsStale:&stale error:nil];
            if (![folder.path isEqualToString:dir] || ![folder startAccessingSecurityScopedResource]) return false;
            rememberFolder(folder);
            if (stale) {
                NSData *next = [folder bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
                    includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
                if (next) [prefs setObject:next forKey:key];
            }
            return true;
        }
        dir = dir.stringByDeletingLastPathComponent;
    }
    return true;
}

@interface DocumentPicker : NSObject <UIDocumentPickerDelegate>
@property(nonatomic) BOOL font;
@property(nonatomic) BOOL folder;
@end
@implementation DocumentPicker
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    if (self.folder) xmedia_folder_selected("", "");
    else xmedia_selected("", "");
}
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *file = urls.firstObject;
    if (self.folder) {
        if (!file.isFileURL || ![file startAccessingSecurityScopedResource]) {
            xmedia_folder_selected("", "无法访问所选目录");
            return;
        }
        NSData *bookmark = [file bookmarkDataWithOptions:NSURLBookmarkCreationMinimalBookmark
            includingResourceValuesForKeys:nil relativeToURL:nil error:nil];
        if (!bookmark) {
            [file stopAccessingSecurityScopedResource];
            xmedia_folder_selected("", "无法保存文件夹授权");
            return;
        }
        rememberFolder(file);
        [NSUserDefaults.standardUserDefaults setObject:bookmark forKey:[@"xmedia.folder." stringByAppendingString:file.path]];
        xmedia_folder_selected(file.path.UTF8String, "");
    } else if (self.font) xmedia_font_selected(file.path.UTF8String ?: "", "");
    else xmedia_selected(file.path.UTF8String ?: "", "");
}
@end

bool xmedia_reduce_motion(void) { return UIAccessibilityIsReduceMotionEnabled(); }

static void presentPicker(BOOL font, BOOL folder) {
    static DocumentPicker *delegate;
    if (!delegate) delegate = [DocumentPicker new];
    delegate.font = font;
    delegate.folder = folder;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class] || scene.activationState != UISceneActivationStateForegroundActive) continue;
        UIViewController *root = ((UIWindowScene *)scene).keyWindow.rootViewController;
        if (!root) continue;
        UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
            initForOpeningContentTypes:@[folder ? UTTypeFolder : (font ? UTTypeFont : UTTypeData)] asCopy:!folder];
        picker.delegate = delegate;
        [root presentViewController:picker animated:YES completion:nil];
        return;
    }
    if (folder) xmedia_folder_selected("", "无法打开文件夹选择器");
    else xmedia_selected("", "无法打开文件选择器");
}
void xmedia_pick(bool font) { presentPicker(font, NO); }
void xmedia_pick_folder(void) { presentPicker(NO, YES); }

void xmedia_speak(const char *text, float rate) {
    static AVSpeechSynthesizer *reader;
    if (!reader) reader = [AVSpeechSynthesizer new];
    [reader stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
    if (!text || !*text) return;
    AVSpeechUtterance *utterance = [AVSpeechUtterance speechUtteranceWithString:[NSString stringWithUTF8String:text]];
    utterance.rate = MIN(AVSpeechUtteranceMaximumSpeechRate, AVSpeechUtteranceDefaultSpeechRate * rate);
    [reader speakUtterance:utterance];
}

int main(void) {
    @autoreleasepool {
        [[AVAudioSession sharedInstance] setCategory:AVAudioSessionCategoryPlayback error:nil];
        xmedia_main();
    }
    return 0;
}
