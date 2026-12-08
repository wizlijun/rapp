// Standalone AppKit regression probe: compile production code without Flutter or a live remote session.
#import "../Runner/ComposerNative.m"

static void check(BOOL okay, NSString *what) {
    if(!okay){fprintf(stderr,"FAIL: %s\n",what.UTF8String);exit(1);}
}
static NSMutableArray *messages;
static CFDataRef receive(CFMessagePortRef port,SInt32 mid,CFDataRef data,void *info) {
    id value=[NSJSONSerialization JSONObjectWithData:(__bridge NSData *)data options:0 error:nil];
    if(value)[messages addObject:value];return NULL;
}
static void pump(void) {CFRunLoopRunInMode(kCFRunLoopDefaultMode,.02,false);}
static NSDictionary *style(NSNumber *color) {
    return @{@"font":@"Helvetica",@"fallback":@[@"PingFang SC"],@"size":@15,@"lineHeight":@22,
             @"color":color,@"hintColor":@0xff93c9dd,@"cursor":color,@"hint":@"写给 Terminal",@"maxHeight":@180};
}
static NSDictionary *packet(SumiCandidatesBridge *bridge, NSString *type) {
    NSMutableDictionary *m=[[bridge message:type]mutableCopy];m[@"token"]=bridge.token;return m;
}
/// A drag of what is on [board], at the window's origin.
@interface FakeDrag : NSObject
@property(nonatomic,strong) NSPasteboard *draggingPasteboard;
@end
@implementation FakeDrag
- (NSPoint)draggingLocation {return NSMakePoint(20,20);}
- (NSDragOperation)draggingSourceOperationMask {return NSDragOperationCopy|NSDragOperationGeneric;}
- (id)draggingSource {return nil;}
- (NSInteger)draggingSequenceNumber {return 1;}
- (NSInteger)numberOfValidItemsForDrop {return 1;}
- (void)setNumberOfValidItemsForDrop:(NSInteger)n {}
@end
/// Where a terminal's editor passes files on to: the calls it got.
@interface FakeDrop : NSObject <NSDraggingDestination>
@property(nonatomic,strong) NSMutableArray<NSString *> *calls;
@end
@implementation FakeDrop
- (NSDragOperation)draggingEntered:(id)s {[self.calls addObject:@"entered"];return NSDragOperationNone;}
- (NSDragOperation)draggingUpdated:(id)s {[self.calls addObject:@"updated"];return NSDragOperationCopy;}
- (void)draggingExited:(id)s {[self.calls addObject:@"exited"];}
- (BOOL)prepareForDragOperation:(id)s {return YES;}
- (BOOL)performDragOperation:(id)s {[self.calls addObject:@"dropped"];return YES;}
@end
/// The whole of a drag and its drop, as AppKit calls it; the operation it ended with.
static NSDragOperation drop(NSTextView *t, NSPasteboard *board) {
    FakeDrag *d=[FakeDrag new];d.draggingPasteboard=board;id<NSDraggingInfo> info=(id)d;
    [t draggingEntered:info];
    NSDragOperation op=[t draggingUpdated:info];
    if(op==NSDragOperationNone)[t draggingExited:info];
    else if([t prepareForDragOperation:info] && [t performDragOperation:info])[t concludeDragOperation:info];
    return op;
}
int main(void) {@autoreleasepool {
    [NSApplication sharedApplication];
    RappComposerView *v=[[RappComposerView alloc]initWithFrame:NSMakeRect(0,0,500,48)];
    [v configure:style(@0xff7dff9e)];
    check(v.text.font.pointSize==15 && v.lineHeight==22,@"body metrics");
    check([[v.text validAttributesForMarkedText]containsObject:v.bridge.marker],@"opt-in marker");
    __block int changed=0;
    v.event=^(NSString *method,id args,void (^reply)(id)){
        if([method isEqual:@"changed"])changed++;
    };
    [v perform:@"set" text:@"草稿 " reply:^(id _){}];
    {   // ⌘V with only an image on the clipboard: the host reads it, so 粘贴 must stay enabled.
        NSPasteboard *pb=NSPasteboard.generalPasteboard;NSMutableArray *saved=[NSMutableArray new];
        for(NSPasteboardItem *item in pb.pasteboardItems){
            NSPasteboardItem *copy=[NSPasteboardItem new];
            for(NSPasteboardType type in item.types){NSData *d=[item dataForType:type];if(d)[copy setData:d forType:type];}
            [saved addObject:copy];
        }
        NSImage *image=[[NSImage alloc]initWithSize:NSMakeSize(4,4)];
        [image lockFocus];[NSColor.redColor set];NSRectFill(NSMakeRect(0,0,4,4));[image unlockFocus];
        [pb clearContents];[pb writeObjects:@[image]];
        NSMenuItem *item=[[NSMenuItem alloc]initWithTitle:@"Paste" action:@selector(paste:) keyEquivalent:@"v"];
        BOOL enabled=[v.text validateMenuItem:item];
        __block BOOL pasted=NO;void (^was)(NSString *,id,void (^)(id))=v.event;
        v.event=^(NSString *method,id args,void (^reply)(id)){if([method isEqual:@"paste"])pasted=YES;};
        [NSApp sendAction:@selector(paste:) to:v.text from:item];v.event=was;
        [pb clearContents];if(saved.count)[pb writeObjects:saved];
        check(enabled && pasted,@"image-only clipboard: paste stays enabled and reaches the host");
    }
    NSMutableAttributedString *marked=[[NSMutableAttributedString alloc]initWithString:@"ni"
        attributes:@{NSBackgroundColorAttributeName:NSColor.blueColor,NSFontAttributeName:[NSFont systemFontOfSize:30]}];
    [v.text setMarkedText:marked selectedRange:NSMakeRange(2,0) replacementRange:NSMakeRange(NSNotFound,0)];
    NSDictionary *mark=[v.text.textStorage attributesAtIndex:3 effectiveRange:nil];
    check([mark[NSFontAttributeName]pointSize]==15 && !mark[NSBackgroundColorAttributeName],@"preedit uses body style");
    __block NSString *read=nil,*taken=nil;
    [v perform:@"insert" text:@"!" reply:^(id _){}];
    [v perform:@"read" text:nil reply:^(id text){read=text;}];
    [v perform:@"take" text:nil reply:^(id text){taken=text;}];
    check(!read && !taken,@"text operations wait for IME commit");
    [v.text insertText:@"你" replacementRange:NSMakeRange(NSNotFound,0)];
    check([read isEqual:@"草稿 你!"] && [taken isEqual:read] && !v.text.string.length,@"FIFO commit then insert/read/take exactly once");
    check(!v.text.hasMarkedText && v.text.normalSelection==nil,@"normal selection restored");
    [v perform:@"set" text:@"正文保持不变" reply:^(id _){}];
    NSString *before=[v.text.string copy];
    messages=[NSMutableArray new];
    NSString *replyName=[SumiCandidateReplyPrefix stringByAppendingString:NSUUID.UUID.UUIDString];
    CFMessagePortRef port=CFMessagePortCreateLocal(NULL,(__bridge CFStringRef)replyName,receive,NULL,NULL);
    check(port!=NULL,@"test IME port");
    CFRunLoopSourceRef source=CFMessagePortCreateRunLoopSource(NULL,port,0);
    CFRunLoopAddSource(CFRunLoopGetMain(),source,kCFRunLoopDefaultMode);
    v.bridge.eligible=^NSString *{return @"test-document";};
    [v.bridge receive:@{@"v":@1,@"type":@"hello",@"token":v.bridge.token,@"context":@"ctx",@"reply":replyName}];
    pump();check([messages.lastObject[@"type"]isEqual:@"ready"],@"hello/ready handshake");
    NSMutableDictionary *snapshot=[packet(v.bridge,@"snapshot")mutableCopy];
    snapshot[@"serial"]=@"1";snapshot[@"cursor"]=@0;snapshot[@"hasPrev"]=@NO;snapshot[@"hasNext"]=@YES;
    snapshot[@"candidates"]=@[@{@"index":@0,@"text":@"你好",@"label":@"1",@"comment":@""},
                              @{@"index":@1,@"text":@"拟好",@"label":@"2",@"comment":@""}];
    [v.bridge receive:snapshot];pump();
    check(!v.bridge.prepared && v.candidates.hidden,@"no prepared ACK before Flutter expands the view");
    [v setFrameSize:NSMakeSize(500,v.reportedHeight)];pump();
    check([messages.lastObject[@"type"]isEqual:@"prepared"] && v.candidates.hidden,@"layout prepared, still not presented");
    NSMutableDictionary *present=[packet(v.bridge,@"present")mutableCopy];present[@"serial"]=@"1";
    [v.bridge receive:present];
    check(!v.candidates.hidden && [before isEqual:v.text.string],@"candidate present does not change body");
    check(v.candidates.rowCount==1 && v.candidates.frame.size.height==22+13 && v.reportedHeight==48+22+13,
          @"one candidate row with the body's 13pt inset below it");
    NSDictionary *candidate=[v.candidates.items.firstObject.text attributesAtIndex:2 effectiveRange:nil];
    check([candidate[NSForegroundColorAttributeName]isEqual:v.attributes[NSForegroundColorAttributeName]] &&
          [candidate[NSFontAttributeName]isEqual:v.attributes[NSFontAttributeName]],@"candidates inherit exact font and color");
    for(NSNumber *color in @[@0xff7dff9e,@0xffe9faff,@0xfff4f4f2]){
        [v configure:style(color)];
        NSDictionary *a=[v.candidates.items.firstObject.text attributesAtIndex:2 effectiveRange:nil];
        check([a[NSForegroundColorAttributeName]isEqual:v.attributes[NSForegroundColorAttributeName]],@"theme changes affect body and candidates together");
    }
    NSBitmapImageRep *image=[v bitmapImageRepForCachingDisplayInRect:v.bounds];
    [v cacheDisplayInRect:v.bounds toBitmapImageRep:image];
    [[image representationUsingType:NSBitmapImageFileTypePNG properties:@{}]writeToFile:@"/tmp/rapp-composer-native.png" atomically:YES];
    NSUInteger count=messages.count;
    [v.bridge selectIndex:1];[v.bridge selectIndex:1];pump();
    check(messages.count==count+1 && [messages.lastObject[@"type"]isEqual:@"select"] &&
          [messages.lastObject[@"index"]intValue]==1,@"selection uses original index and cannot duplicate");
    [v.bridge receive:present];[v.bridge selectIndex:1];pump();
    check(messages.count==count+1,@"duplicate present cannot re-enable consumed selection");
    NSMutableDictionary *stale=[packet(v.bridge,@"release")mutableCopy];stale[@"lease"]=NSUUID.UUID.UUIDString;
    [v.bridge receive:stale];check(v.bridge.connected,@"old release cannot revoke current lease");
    v.bridge.lastSeen=CACurrentMediaTime()-2;[v.bridge checkLease];
    check(!v.bridge.connected && v.candidates.hidden && [before isEqual:v.text.string],@"timeout clears candidates without touching text");
    check(v.reportedHeight==48+22+13,@"the candidate row stays reserved while composing, so the box does not jump");
    [v perform:@"set" text:@"" reply:^(id _){}];
    check(v.reportedHeight==48,@"an empty draft gives the reserved row back");
    [v perform:@"set" text:before reply:^(id _){}];
    pump();
    [v.bridge receive:@{@"v":@1,@"type":@"hello",@"token":v.bridge.token,@"context":@"ctx2",@"reply":replyName}];
    pump();
    NSMutableArray *many=[NSMutableArray new];
    for(int i=0;i<35;i++)[many addObject:@{@"index":@(i),@"text":@"很长的中文候选词",@"label":[NSString stringWithFormat:@"%d",i+1],@"comment":@""}];
    snapshot=[packet(v.bridge,@"snapshot")mutableCopy];
    [snapshot addEntriesFromDictionary:@{@"serial":@"2",@"cursor":@17,@"hasPrev":@NO,@"hasNext":@NO,@"candidates":many}];
    [v setFrameSize:NSMakeSize(120,180)];[v.bridge receive:snapshot];
    present=[packet(v.bridge,@"present")mutableCopy];present[@"serial"]=@"2";[v.bridge receive:present];
    check(v.candidates.rowCount==1 && v.candidates.localPageCount>1 && v.candidates.localPage>0,@"long candidates never wrap: one row, local pages follow the selected candidate");
    check([v.candidates.items filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(SumiCandidateItem *item,id _){return !item.action && item.candidateIndex==17;}]].count==1,@"local pages preserve original candidate indices");
    [v setFrameSize:NSMakeSize(1,180)];
    check(!v.bridge.connected && v.candidates.hidden,@"insufficient space releases the default candidate window");
    [v setFrameSize:NSMakeSize(500,48)];
    [v.text setMarkedText:@"shi" selectedRange:NSMakeRange(3,0) replacementRange:NSMakeRange(NSNotFound,0)];
    __block NSString *detached=nil;[v perform:@"read" text:nil reply:^(id text){detached=text;}];
    [v viewWillMoveToWindow:nil];
    check(detached!=nil && [detached hasSuffix:@"shi"],@"detach preserves visible preedit and drains draft read");
    [v close];CFRunLoopRemoveSource(CFRunLoopGetMain(),source,kCFRunLoopDefaultMode);CFRelease(source);CFMessagePortInvalidate(port);CFRelease(port);
    {   // A voice tidy's result replaces the original in one step that ⌘Z takes back (spec voice-ai-tidy §8.2).
        NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,500,48) styleMask:NSWindowStyleMaskTitled
            backing:NSBackingStoreBuffered defer:YES];
        w.releasedWhenClosed=NO;
        RappComposerView *u=[[RappComposerView alloc]initWithFrame:NSMakeRect(0,0,500,48)];
        [u configure:style(@0xff7dff9e)];[w.contentView addSubview:u];[w makeFirstResponder:u.text];
        [u perform:@"set" text:@"嗯那个原话" reply:^(id _){}];
        [u perform:@"replaceAll" text:@"原话。" reply:^(id _){}];
        check([u.text.string isEqual:@"原话。"] && u.text.selectedRange.location==3,@"replaceAll: new text, caret at the end");
        [u.text.undoManager undo];
        check([u.text.string isEqual:@"嗯那个原话"],@"one undo after replaceAll gives the original back");
        check(!u.text.undoManager.canUndo,@"set leaves nothing to undo before it");
        [u close];[w close];
    }
    {   // ✕ on an attachment: its chip goes as one undoable edit, the caret keeps its place in the text.
        NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,500,48) styleMask:NSWindowStyleMaskTitled
                                                 backing:NSBackingStoreBuffered defer:YES];
        w.releasedWhenClosed=NO;
        RappComposerView *u=[[RappComposerView alloc]initWithFrame:NSMakeRect(0,0,500,48)];
        [u configure:style(@0xff7dff9e)];[w.contentView addSubview:u];[w makeFirstResponder:u.text];
        unichar mark=0xFDD0;NSString *m=[NSString stringWithCharacters:&mark length:1];
        [u setChips:@{@(mark):@"[a.txt]"}];
        NSString *full=[NSString stringWithFormat:@"看%@的",m];
        __block NSString *now=nil;
        [u perform:@"set" text:full reply:^(id _){}];
        NSUInteger from[]={1,2,3},to[]={1,1,2};
        for(int i=0;i<3;i++){
            [u.text setSelectedRange:NSMakeRange(from[i],0)];
            [u perform:@"removeMark" text:m reply:^(id _){}];
            check([u.text.string isEqual:@"看的"] && u.text.selectedRange.location==to[i],@"removeMark: the chip is out, the caret stays");
            [u.text.undoManager undo];
            [u perform:@"read" text:nil reply:^(id text){now=text;}];
            check([now isEqual:full],@"one undo after removeMark gives the chip back");
        }
        [u.text setSelectedRange:NSMakeRange(3,0)];
        [u.text setMarkedText:@"ni" selectedRange:NSMakeRange(2,0) replacementRange:NSMakeRange(NSNotFound,0)];
        [u perform:@"removeMark" text:m reply:^(id _){}];
        [u.text insertText:@"你" replacementRange:NSMakeRange(NSNotFound,0)];
        check([u.text.string isEqual:@"看的你"],@"removeMark waits for the IME commit");
        [u close];[w close];
    }
    {   // Zoomed (+1 is 22 × 1.15 = 25.3 per line): whole-point heights, and a pixel-snapped frame never scrolls.
        for(NSNumber *kn in @[@1.15,@1.3,@1.75])for(int reserve=0;reserve<2;reserve++){
            double k=kn.doubleValue;
            RappComposerView *z=[[RappComposerView alloc]initWithFrame:NSMakeRect(0,0,500,48)];
            NSMutableDictionary *s=[style(@0xffffffff)mutableCopy];s[@"size"]=@(15*k);s[@"lineHeight"]=@(22*k);s[@"maxHeight"]=@300;
            [z configure:s];[z perform:@"set" text:@"一\n二" reply:^(id _){}];
            z.reserveRow=reserve;[z measure];
            CGFloat h=z.reportedHeight;
            check(h==floor(h),@"zoomed height is whole points");
            for(int m=0;m<2;m++){
                [z setFrameSize:NSMakeSize(500,m?floor(h):floor(h*2)/2)];
                check(z.scroll.documentView.frame.size.height<=z.scroll.contentSize.height+.001,
                      @"a zoomed box snapped to pixels does not scroll");
            }
            [z close];
        }
    }
    {   // Files dragged onto a terminal's editor are passed on, never text; an app session's editor takes them as before.
        NSWindow *w=[[NSWindow alloc]initWithContentRect:NSMakeRect(0,0,500,48) styleMask:NSWindowStyleMaskTitled
                                                 backing:NSBackingStoreBuffered defer:YES];
        w.releasedWhenClosed=NO;
        RappComposerView *u=[[RappComposerView alloc]initWithFrame:NSMakeRect(0,0,500,48)];
        [u configure:style(@0xff7dff9e)];[w.contentView addSubview:u];
        NSPasteboard *files=[NSPasteboard pasteboardWithUniqueName],*text=[NSPasteboard pasteboardWithUniqueName],
            *promise=[NSPasteboard pasteboardWithUniqueName];
        NSPasteboardItem *item=[NSPasteboardItem new]; // as Finder: the name comes as text too
        [item setString:@"file:///etc/hosts" forType:NSPasteboardTypeFileURL];[item setString:@"hosts" forType:NSPasteboardTypeString];
        [files writeObjects:@[item]];
        [text clearContents];[text setString:@"字" forType:NSPasteboardTypeString];
        [promise declareTypes:NSFilePromiseReceiver.readableDraggedTypes owner:nil];
        FakeDrop *to=[FakeDrop new];to.calls=[NSMutableArray new];

        [u perform:@"set" text:@"" reply:^(id _){}];
        check(drop(u.text,files)!=NSDragOperationNone && [u.text.string containsString:@"hosts"],@"app session: files go in as text");
        u.fileDrop=to;
        [u perform:@"set" text:@"看" reply:^(id _){}];
        check(drop(u.text,files)==NSDragOperationCopy && [u.text.string isEqual:@"看"],@"terminal: no path as text");
        check([to.calls isEqual:(@[@"entered",@"updated",@"dropped"])],@"terminal: files are passed on");
        [to.calls removeAllObjects];
        check(drop(u.text,promise)==NSDragOperationNone && [u.text.string isEqual:@"看"],@"terminal: no promised file");
        check(drop(u.text,text)!=NSDragOperationNone && [u.text.string containsString:@"字"],@"terminal: text still drops in");
        check(!to.calls.count,@"terminal: only files are passed on");
        for(NSPasteboard *b in @[files,text,promise])[b releaseGlobally];
        [u close];[w close];
    }
    printf("PASS: native composition/FIFO, theme inheritance, bridge handoff, stale/duplicate rejection, timeout, detach (%d changes)\n",changed);
}return 0;}
