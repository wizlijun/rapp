#import <AppKit/AppKit.h>

NS_ASSUME_NONNULL_BEGIN
/// One session's editor. Text stays in NSTextStorage; the channel only reads on demand.
@interface RappComposerView : NSView
@property(nonatomic,copy,nullable) void (^event)(NSString *, id _Nullable, void (^ _Nullable)(id _Nullable));
/// A terminal's editor: who takes the files dragged onto it. Nil (an app session): the text view does as it always did.
@property(nonatomic,weak,nullable) id<NSDraggingDestination> fileDrop;
- (void)configure:(NSDictionary *)style;
/// Block chips' labels by mark (a UTF-16 unit): each such character that `set`/`insert` bring in shows as a
/// chip, and `read`/`take` give it back as that character.
- (void)setChips:(NSDictionary<NSNumber *, NSString *> *)labels;
- (void)perform:(NSString *)method text:(nullable NSString *)text reply:(void (^)(id _Nullable))reply;
- (void)close;
@end

/// The writing panel's shortcut (a macOS key code and ⌃ ⌥ ⇧ ⌘ modifier bits; ⌃↩ until set): the editor hands it to
/// the window (`toggleFocus`) instead of typing it. ↩ and the keypad's enter are one key here.
void RappComposerSetHotkey(unsigned short keyCode, NSUInteger flags);
NS_ASSUME_NONNULL_END
