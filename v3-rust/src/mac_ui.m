#import <Cocoa/Cocoa.h>
#import <QuartzCore/QuartzCore.h>
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>
#include <float.h>
#include <math.h>
#include <pthread.h>
#include <string.h>

static NSColor *col_rgb(CGFloat r, CGFloat g, CGFloat b, CGFloat a) {
    return [NSColor colorWithSRGBRed:r/255.0 green:g/255.0 blue:b/255.0 alpha:a];
}

// ── Thread-safe action queue polled by winit every 20ms ──────────────
static pthread_mutex_t g_act_lock = PTHREAD_MUTEX_INITIALIZER;
static int g_act_queue[32];
static int g_act_head = 0;
static int g_act_tail = 0;

static void push_action(int code) {
    pthread_mutex_lock(&g_act_lock);
    int next = (g_act_tail + 1) % 32;
    if (next != g_act_head) {
        g_act_queue[g_act_tail] = code;
        g_act_tail = next;
    }
    pthread_mutex_unlock(&g_act_lock);
}

int mac_ui_poll_action(void) {
    pthread_mutex_lock(&g_act_lock);
    int code = 0;
    if (g_act_head != g_act_tail) {
        code = g_act_queue[g_act_head];
        g_act_head = (g_act_head + 1) % 32;
    }
    pthread_mutex_unlock(&g_act_lock);
    return code;
}

// ── Crisp 3-triangle AVA brand mark (exact brand geometry) ───────────
@interface AvaLogoView : NSView
@property (nonatomic, assign) int stateKind; // 0 idle, 1 rec, 2 proc
@end

@implementation AvaLogoView
- (void)drawRect:(NSRect)dirtyRect {
    (void)dirtyRect;
    CGFloat w = self.bounds.size.width;
    CGFloat h = self.bounds.size.height;
    CGFloat sx = w / 128.0;
    CGFloat sy = h / 64.0;

    // SVG y=41.48 is near top, y=86.52 is near bottom
    CGFloat yTop = (64.0 - (41.48 - 32.0)) * sy;
    CGFloat yBot = (64.0 - (86.52 - 32.0)) * sy;

    NSColor *blue = col_rgb(37, 99, 235, 1.0);
    NSColor *mid = col_rgb(109, 40, 217, 1.0);
    if (self.stateKind == 1) {
        mid = col_rgb(239, 68, 68, 1.0);   // Recording red
    } else if (self.stateKind == 2) {
        mid = col_rgb(56, 189, 248, 1.0);  // Processing cyan
    }

    NSBezierPath *p1 = [NSBezierPath bezierPath];
    [p1 moveToPoint:NSMakePoint(6.0 * sx, yBot)];
    [p1 lineToPoint:NSMakePoint(32.0 * sx, yTop)];
    [p1 lineToPoint:NSMakePoint(58.0 * sx, yBot)];
    [p1 closePath];
    [blue setFill];
    [p1 fill];

    NSBezierPath *p2 = [NSBezierPath bezierPath];
    [p2 moveToPoint:NSMakePoint(38.0 * sx, yTop)];
    [p2 lineToPoint:NSMakePoint(64.0 * sx, yBot)];
    [p2 lineToPoint:NSMakePoint(90.0 * sx, yTop)];
    [p2 closePath];
    [mid setFill];
    [p2 fill];

    NSBezierPath *p3 = [NSBezierPath bezierPath];
    [p3 moveToPoint:NSMakePoint(70.0 * sx, yBot)];
    [p3 lineToPoint:NSMakePoint(96.0 * sx, yTop)];
    [p3 lineToPoint:NSMakePoint(122.0 * sx, yBot)];
    [p3 closePath];
    [blue setFill];
    [p3 fill];
}
@end

static NSView *make_card(NSRect frame, NSColor *bg, CGFloat radius, CGFloat borderAlpha) {
    NSView *v = [[NSView alloc] initWithFrame:frame];
    v.wantsLayer = YES;
    v.layer.backgroundColor = bg.CGColor;
    v.layer.cornerRadius = radius;
    v.layer.borderWidth = 1.0;
    v.layer.borderColor = col_rgb(10, 12, 16, borderAlpha).CGColor;
    return v;
}

static NSTextField *make_label(NSRect frame, NSString *text, CGFloat size, NSFontWeight weight, NSColor *color, NSTextAlignment align) {
    NSTextField *tf = [[NSTextField alloc] initWithFrame:frame];
    tf.stringValue = text ?: @"";
    tf.editable = NO;
    tf.selectable = NO;
    tf.bezeled = NO;
    tf.drawsBackground = NO;
    tf.font = [NSFont systemFontOfSize:size weight:weight];
    tf.textColor = color;
    tf.alignment = align;
    tf.lineBreakMode = NSLineBreakByTruncatingTail;
    return tf;
}

static NSButton *make_pill_button(NSRect frame, NSString *title, NSColor *bg, NSColor *fg, id target, SEL action) {
    NSButton *btn = [[NSButton alloc] initWithFrame:frame];
    btn.title = @"";
    btn.bordered = NO;
    btn.bezelStyle = NSBezelStyleRounded;
    btn.wantsLayer = YES;
    btn.layer.backgroundColor = bg.CGColor;
    btn.layer.cornerRadius = frame.size.height / 2.0;
    btn.layer.borderWidth = 1.0;
    btn.layer.borderColor = col_rgb(10, 12, 16, [bg isEqual:col_rgb(255,255,255,1.0)] ? 0.14 : 0.04).CGColor;
    NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
    ps.alignment = NSTextAlignmentCenter;
    NSAttributedString *attr = [[NSAttributedString alloc] initWithString:title attributes:@{
        NSFontAttributeName: [NSFont systemFontOfSize:12.5 weight:NSFontWeightSemibold],
        NSForegroundColorAttributeName: fg,
        NSParagraphStyleAttributeName: ps
    }];
    btn.attributedTitle = attr;
    btn.target = target;
    btn.action = action;
    return btn;
}

static void style_pill_button(NSButton *btn, NSString *title, NSColor *bg, NSColor *fg, CGFloat borderAlpha) {
    btn.layer.backgroundColor = bg.CGColor;
    btn.layer.borderColor = col_rgb(10, 12, 16, borderAlpha).CGColor;
    NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
    ps.alignment = NSTextAlignmentCenter;
    btn.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:@{
        NSFontAttributeName: [NSFont systemFontOfSize:12.5 weight:NSFontWeightSemibold],
        NSForegroundColorAttributeName: fg,
        NSParagraphStyleAttributeName: ps
    }];
}

@interface AvaUiController : NSObject <NSWindowDelegate>
@property (nonatomic, strong) NSWindow *window;
@property (nonatomic, strong) AvaLogoView *logoView;
@property (nonatomic, strong) NSTextField *modelBadge;
@property (nonatomic, strong) NSView *statusDot;
@property (nonatomic, strong) NSTextField *statusLabel;
@property (nonatomic, strong) NSView *levelFill;
@property (nonatomic, assign) CGFloat levelTrackWidth;
@property (nonatomic, strong) NSButton *dictateBtn;
@property (nonatomic, strong) NSTextField *micStatus;
@property (nonatomic, strong) NSButton *micBtn;
@property (nonatomic, strong) NSTextField *axStatus;
@property (nonatomic, strong) NSButton *axBtn;
@property (nonatomic, strong) NSTextField *wordsVal;
@property (nonatomic, strong) NSTextField *savedVal;
@property (nonatomic, strong) NSTextView *historyView;
@property (nonatomic, strong) NSButton *upiCopyBtn;
@property (nonatomic, strong) NSTimer *permTimer;
@end

static AvaUiController *g_ui = nil;

@implementation AvaUiController

- (BOOL)windowShouldClose:(NSWindow *)sender {
    // Keep AVA alive in the top-right menu bar when closing the window
    [sender orderOut:nil];
    return NO;
}

- (void)onToggleDictate:(id)sender { (void)sender; push_action(1); }
- (void)onCopyLast:(id)sender      { (void)sender; push_action(2); }
- (void)onExportMd:(id)sender      { (void)sender; push_action(3); }
- (void)onCopyUpi:(id)sender       {
    (void)sender;
    push_action(4);
    style_pill_button(self.upiCopyBtn, @"Copied!", col_rgb(22, 163, 74, 1.0), NSColor.whiteColor, 0.0);
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1.6 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
        if (g_ui) {
            style_pill_button(g_ui.upiCopyBtn, @"Copy UPI", col_rgb(248, 249, 252, 1.0), col_rgb(10, 12, 16, 1.0), 0.12);
        }
    });
}
- (void)onQuit:(id)sender          { (void)sender; push_action(5); }

- (void)onAllowMic:(id)sender {
    (void)sender;
    AVAuthorizationStatus st = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (st == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            (void)granted;
            dispatch_async(dispatch_get_main_queue(), ^{ [self refreshPermissions]; });
        }];
    } else {
        NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"];
        if (url) [[NSWorkspace sharedWorkspace] openURL:url];
    }
}

- (void)onAllowAx:(id)sender {
    (void)sender;
    NSDictionary *opts = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
    (void)AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)opts);
    NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"];
    if (url) [[NSWorkspace sharedWorkspace] openURL:url];
    [self refreshPermissions];
}

- (void)refreshPermissions {
    // Microphone
    AVAuthorizationStatus mic = [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
    if (mic == AVAuthorizationStatusAuthorized) {
        self.micStatus.stringValue = @"Allowed";
        self.micStatus.textColor = col_rgb(22, 163, 74, 1.0);
        style_pill_button(self.micBtn, @"OK", col_rgb(236, 253, 245, 1.0), col_rgb(21, 128, 61, 1.0), 0.08);
    } else if (mic == AVAuthorizationStatusDenied || mic == AVAuthorizationStatusRestricted) {
        self.micStatus.stringValue = @"Open Settings";
        self.micStatus.textColor = col_rgb(217, 119, 6, 1.0);
        style_pill_button(self.micBtn, @"Settings", col_rgb(255, 247, 237, 1.0), col_rgb(180, 83, 9, 1.0), 0.10);
    } else {
        self.micStatus.stringValue = @"Needed";
        self.micStatus.textColor = col_rgb(217, 119, 6, 1.0);
        style_pill_button(self.micBtn, @"Allow", col_rgb(34, 100, 229, 1.0), NSColor.whiteColor, 0.0);
    }

    // Accessibility (required for global Option+Command & auto-paste)
    BOOL ax = AXIsProcessTrusted();
    if (ax) {
        self.axStatus.stringValue = @"Allowed";
        self.axStatus.textColor = col_rgb(22, 163, 74, 1.0);
        style_pill_button(self.axBtn, @"OK", col_rgb(236, 253, 245, 1.0), col_rgb(21, 128, 61, 1.0), 0.08);
    } else {
        self.axStatus.stringValue = @"Needed for hotkey";
        self.axStatus.textColor = col_rgb(217, 119, 6, 1.0);
        style_pill_button(self.axBtn, @"Enable", col_rgb(107, 37, 214, 1.0), NSColor.whiteColor, 0.0);
    }
}

@end

void mac_ui_init(const char *model_label, const char *arch_label) {
    if (g_ui != nil) return;

    NSString *modelStr = model_label ? [NSString stringWithUTF8String:model_label] : @"Local AI";
    NSString *archStr  = arch_label  ? [NSString stringWithUTF8String:arch_label]  : @"macOS";

    AvaUiController *ui = [[AvaUiController alloc] init];
    g_ui = ui;

    NSRect winRect = NSMakeRect(0, 0, 540, 680);
    NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable;
    NSWindow *win = [[NSWindow alloc] initWithContentRect:winRect styleMask:style backing:NSBackingStoreBuffered defer:NO];
    win.title = @"AVA — AGNAA™ Voice Agent";
    win.backgroundColor = NSColor.whiteColor;
    win.releasedWhenClosed = NO;
    win.delegate = ui;
    ui.window = win;

    NSView *root = win.contentView;
    root.wantsLayer = YES;
    root.layer.backgroundColor = NSColor.whiteColor.CGColor;

    NSColor *ink    = col_rgb(10, 12, 16, 1.0);
    NSColor *muted  = col_rgb(90, 99, 117, 1.0);
    NSColor *cardBg = col_rgb(248, 249, 252, 1.0);
    NSColor *blue   = col_rgb(34, 100, 229, 1.0);

    // 1. Header (y: 604..662)
    NSView *logoTile = make_card(NSMakeRect(24, 610, 56, 42), NSColor.whiteColor, 12, 0.09);
    AvaLogoView *lv = [[AvaLogoView alloc] initWithFrame:NSMakeRect(8, 11, 40, 20)];
    [logoTile addSubview:lv];
    [root addSubview:logoTile];
    ui.logoView = lv;

    [root addSubview:make_label(NSMakeRect(92, 631, 200, 24), @"AVA", 20, NSFontWeightBold, ink, NSTextAlignmentLeft)];
    [root addSubview:make_label(NSMakeRect(92, 611, 250, 17), @"AGNAA™ Voice Agent · 100% Local AI", 11.5, NSFontWeightRegular, muted, NSTextAlignmentLeft)];

    NSView *badgeWrap = make_card(NSMakeRect(348, 617, 168, 28), cardBg, 14, 0.09);
    ui.modelBadge = make_label(NSMakeRect(8, 5, 152, 18), [NSString stringWithFormat:@"%@ · %@", modelStr, archStr], 11, NSFontWeightSemibold, muted, NSTextAlignmentCenter);
    [badgeWrap addSubview:ui.modelBadge];
    [root addSubview:badgeWrap];

    // 2. Live Status + Test Dictate Card (y: 500..592)
    NSView *statusCard = make_card(NSMakeRect(24, 500, 492, 92), cardBg, 18, 0.09);
    ui.statusDot = [[NSView alloc] initWithFrame:NSMakeRect(18, 56, 10, 10)];
    ui.statusDot.wantsLayer = YES;
    ui.statusDot.layer.cornerRadius = 5;
    ui.statusDot.layer.backgroundColor = col_rgb(22, 163, 74, 1.0).CGColor;
    [statusCard addSubview:ui.statusDot];

    ui.statusLabel = make_label(NSMakeRect(36, 48, 290, 24), @"Ready · Hold ⌥ Option + ⌘ Command", 13.5, NSFontWeightSemibold, ink, NSTextAlignmentLeft);
    [statusCard addSubview:ui.statusLabel];

    CGFloat trackW = 290;
    NSView *levelTrack = [[NSView alloc] initWithFrame:NSMakeRect(18, 22, trackW, 6)];
    levelTrack.wantsLayer = YES;
    levelTrack.layer.cornerRadius = 3;
    levelTrack.layer.backgroundColor = col_rgb(10, 12, 16, 0.08).CGColor;
    [statusCard addSubview:levelTrack];

    ui.levelTrackWidth = trackW;
    ui.levelFill = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 0, 6)];
    ui.levelFill.wantsLayer = YES;
    ui.levelFill.layer.cornerRadius = 3;
    ui.levelFill.layer.backgroundColor = blue.CGColor;
    [levelTrack addSubview:ui.levelFill];

    ui.dictateBtn = make_pill_button(NSMakeRect(334, 28, 140, 36), @"Start Dictation", blue, NSColor.whiteColor, ui, @selector(onToggleDictate:));
    [statusCard addSubview:ui.dictateBtn];
    [root addSubview:statusCard];

    // 3. Shortcut Card (y: 416..486)
    NSView *keyCard = make_card(NSMakeRect(24, 416, 492, 70), NSColor.whiteColor, 16, 0.09);
    NSView *kOpt = make_card(NSMakeRect(16, 17, 78, 36), cardBg, 10, 0.14);
    [kOpt addSubview:make_label(NSMakeRect(0, 8, 78, 20), @"⌥ Option", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentCenter)];
    [keyCard addSubview:kOpt];

    [keyCard addSubview:make_label(NSMakeRect(97, 25, 16, 20), @"+", 14, NSFontWeightRegular, muted, NSTextAlignmentCenter)];

    NSView *kCmd = make_card(NSMakeRect(116, 17, 94, 36), cardBg, 10, 0.14);
    [kCmd addSubview:make_label(NSMakeRect(0, 8, 94, 20), @"⌘ Command", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentCenter)];
    [keyCard addSubview:kCmd];

    [keyCard addSubview:make_label(NSMakeRect(228, 36, 250, 18), @"Hold anywhere, speak, release", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentLeft)];
    [keyCard addSubview:make_label(NSMakeRect(228, 18, 250, 17), @"Clean text pastes straight at your cursor.", 11.5, NSFontWeightRegular, muted, NSTextAlignmentLeft)];
    [root addSubview:keyCard];

    // 4. Permissions Card (y: 318..402)
    NSView *permCard = make_card(NSMakeRect(24, 318, 492, 84), cardBg, 16, 0.09);
    // Mic row
    [permCard addSubview:make_label(NSMakeRect(18, 50, 150, 18), @"Microphone Access", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentLeft)];
    ui.micStatus = make_label(NSMakeRect(250, 50, 130, 18), @"Checking…", 11.5, NSFontWeightMedium, muted, NSTextAlignmentRight);
    [permCard addSubview:ui.micStatus];
    ui.micBtn = make_pill_button(NSMakeRect(392, 46, 82, 26), @"Allow", blue, NSColor.whiteColor, ui, @selector(onAllowMic:));
    [permCard addSubview:ui.micBtn];

    NSView *sep = [[NSView alloc] initWithFrame:NSMakeRect(18, 41, 456, 1)];
    sep.wantsLayer = YES;
    sep.layer.backgroundColor = col_rgb(10, 12, 16, 0.07).CGColor;
    [permCard addSubview:sep];

    // Accessibility row
    [permCard addSubview:make_label(NSMakeRect(18, 13, 180, 18), @"Accessibility (Global Hotkey)", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentLeft)];
    ui.axStatus = make_label(NSMakeRect(250, 13, 130, 18), @"Checking…", 11.5, NSFontWeightMedium, muted, NSTextAlignmentRight);
    [permCard addSubview:ui.axStatus];
    ui.axBtn = make_pill_button(NSMakeRect(392, 9, 82, 26), @"Enable", col_rgb(107, 37, 214, 1.0), NSColor.whiteColor, ui, @selector(onAllowAx:));
    [permCard addSubview:ui.axBtn];
    [root addSubview:permCard];

    // 5. Stats Strip (y: 256..304)
    CGFloat sw = 156;
    NSView *s1 = make_card(NSMakeRect(24, 256, sw, 48), NSColor.whiteColor, 12, 0.08);
    ui.wordsVal = make_label(NSMakeRect(12, 22, sw - 24, 19), @"0", 15, NSFontWeightBold, ink, NSTextAlignmentLeft);
    [s1 addSubview:ui.wordsVal];
    [s1 addSubview:make_label(NSMakeRect(12, 6, sw - 24, 15), @"Words dictated", 10.5, NSFontWeightRegular, muted, NSTextAlignmentLeft)];
    [root addSubview:s1];

    NSView *s2 = make_card(NSMakeRect(24 + sw + 12, 256, sw, 48), NSColor.whiteColor, 12, 0.08);
    ui.savedVal = make_label(NSMakeRect(12, 22, sw - 24, 19), @"0m", 15, NSFontWeightBold, ink, NSTextAlignmentLeft);
    [s2 addSubview:ui.savedVal];
    [s2 addSubview:make_label(NSMakeRect(12, 6, sw - 24, 15), @"Time saved", 10.5, NSFontWeightRegular, muted, NSTextAlignmentLeft)];
    [root addSubview:s2];

    NSView *s3 = make_card(NSMakeRect(24 + (sw + 12) * 2, 256, sw, 48), NSColor.whiteColor, 12, 0.08);
    [s3 addSubview:make_label(NSMakeRect(12, 22, sw - 24, 19), @"0 bytes", 15, NSFontWeightBold, col_rgb(22, 163, 74, 1.0), NSTextAlignmentLeft)];
    [s3 addSubview:make_label(NSMakeRect(12, 6, sw - 24, 15), @"Cloud audio uploaded", 10.5, NSFontWeightRegular, muted, NSTextAlignmentLeft)];
    [root addSubview:s3];

    // 6. Recent Transcripts (y: 66..242)
    NSView *histCard = make_card(NSMakeRect(24, 66, 492, 176), cardBg, 16, 0.09);
    [histCard addSubview:make_label(NSMakeRect(16, 145, 180, 18), @"Recent Transcripts", 12.5, NSFontWeightSemibold, ink, NSTextAlignmentLeft)];
    NSButton *copyBtn = make_pill_button(NSMakeRect(306, 140, 82, 26), @"Copy Last", NSColor.whiteColor, ink, ui, @selector(onCopyLast:));
    [histCard addSubview:copyBtn];
    NSButton *expBtn = make_pill_button(NSMakeRect(396, 140, 80, 26), @"Export .md", NSColor.whiteColor, ink, ui, @selector(onExportMd:));
    [histCard addSubview:expBtn];

    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(14, 12, 464, 120)];
    scroll.hasVerticalScroller = YES;
    scroll.drawsBackground = YES;
    scroll.backgroundColor = NSColor.whiteColor;
    scroll.wantsLayer = YES;
    scroll.layer.cornerRadius = 10;
    scroll.layer.borderWidth = 1.0;
    scroll.layer.borderColor = col_rgb(10, 12, 16, 0.07).CGColor;

    NSTextView *tv = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 460, 120)];
    tv.minSize = NSMakeSize(0.0, 120.0);
    tv.maxSize = NSMakeSize(FLT_MAX, FLT_MAX);
    tv.verticallyResizable = YES;
    tv.horizontallyResizable = NO;
    tv.autoresizingMask = NSViewWidthSizable;
    tv.textContainer.containerSize = NSMakeSize(440.0, FLT_MAX);
    tv.textContainer.widthTracksTextView = YES;
    tv.editable = NO;
    tv.selectable = YES;
    tv.backgroundColor = NSColor.whiteColor;
    tv.textColor = ink;
    tv.font = [NSFont systemFontOfSize:12.5 weight:NSFontWeightRegular];
    tv.textContainerInset = NSMakeSize(10, 10);
    tv.string = @"Click \"Start Dictation\" above or hold ⌥ Option + ⌘ Command in any app to see transcripts here.";
    tv.textColor = muted;
    scroll.documentView = tv;
    [histCard addSubview:scroll];
    ui.historyView = tv;
    [root addSubview:histCard];

    // 7. Footer bar (y: 16..52)
    [root addSubview:make_label(NSMakeRect(24, 24, 290, 18), @"Lifetime Free · UPI: 8826214348@ybl", 11.5, NSFontWeightMedium, muted, NSTextAlignmentLeft)];
    ui.upiCopyBtn = make_pill_button(NSMakeRect(346, 20, 92, 28), @"Copy UPI", cardBg, ink, ui, @selector(onCopyUpi:));
    [root addSubview:ui.upiCopyBtn];
    NSButton *quitBtn = make_pill_button(NSMakeRect(448, 20, 68, 28), @"Quit", NSColor.whiteColor, col_rgb(185, 28, 28, 1.0), ui, @selector(onQuit:));
    [root addSubview:quitBtn];

    [ui refreshPermissions];
    ui.permTimer = [NSTimer scheduledTimerWithTimeInterval:1.5 target:ui selector:@selector(refreshPermissions) userInfo:nil repeats:YES];

    [win center];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    [win makeKeyAndOrderFront:nil];
    [NSApp activateIgnoringOtherApps:YES];
}

void mac_ui_show(void) {
    if (!g_ui || !g_ui.window) return;
    dispatch_async(dispatch_get_main_queue(), ^{
        [g_ui refreshPermissions];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        [g_ui.window makeKeyAndOrderFront:nil];
        [NSApp activateIgnoringOtherApps:YES];
    });
}

void mac_ui_set_status(const char *msg, int kind) {
    if (!g_ui) return;
    NSString *s = msg ? [NSString stringWithUTF8String:msg] : @"";
    g_ui.statusLabel.stringValue = s;
    NSColor *dotColor = col_rgb(22, 163, 74, 1.0);
    int logoState = 0;
    if (kind == 1) {
        dotColor = col_rgb(239, 68, 68, 1.0); // Recording
        logoState = 1;
    } else if (kind == 2 || kind == 3) {
        dotColor = col_rgb(56, 189, 248, 1.0); // Processing / Speaking
        logoState = 2;
    } else if (kind == 4) {
        dotColor = col_rgb(22, 163, 74, 1.0); // Success
    } else if (kind == 5) {
        dotColor = col_rgb(220, 38, 38, 1.0); // Error
    }
    g_ui.statusDot.layer.backgroundColor = dotColor.CGColor;
    g_ui.logoView.stateKind = logoState;
    [g_ui.logoView setNeedsDisplay:YES];
}

void mac_ui_set_recording(int active) {
    if (!g_ui) return;
    if (active) {
        style_pill_button(g_ui.dictateBtn, @"Stop & Transcribe", col_rgb(239, 68, 68, 1.0), NSColor.whiteColor, 0.0);
    } else {
        style_pill_button(g_ui.dictateBtn, @"Start Dictation", col_rgb(34, 100, 229, 1.0), NSColor.whiteColor, 0.0);
        NSRect f = g_ui.levelFill.frame;
        f.size.width = 0;
        g_ui.levelFill.frame = f;
    }
}

void mac_ui_set_level(float level) {
    if (!g_ui) return;
    if (level < 0.0f) level = 0.0f;
    if (level > 1.0f) level = 1.0f;
    // Slight perceptual boost so quiet laptop mics still animate crisply
    float boosted = sqrtf(level) * 1.15f;
    if (boosted > 1.0f) boosted = 1.0f;
    NSRect f = g_ui.levelFill.frame;
    f.size.width = g_ui.levelTrackWidth * boosted;
    g_ui.levelFill.frame = f;
}

void mac_ui_set_entries(const char *transcripts_text, const char *words_str, const char *saved_str) {
    if (!g_ui) return;
    if (words_str) g_ui.wordsVal.stringValue = [NSString stringWithUTF8String:words_str] ?: @"0";
    if (saved_str) g_ui.savedVal.stringValue = [NSString stringWithUTF8String:saved_str] ?: @"0m";
    NSString *body = transcripts_text ? [NSString stringWithUTF8String:transcripts_text] : @"";
    if (body.length == 0) {
        g_ui.historyView.string = @"Click \"Start Dictation\" above or hold ⌥ Option + ⌘ Command in any app to see transcripts here.";
        g_ui.historyView.textColor = col_rgb(90, 99, 117, 1.0);
    } else {
        g_ui.historyView.string = body;
        g_ui.historyView.textColor = col_rgb(10, 12, 16, 1.0);
    }
}

void mac_ui_set_model(const char *model_label, const char *arch_label) {
    if (!g_ui) return;
    NSString *m = model_label ? [NSString stringWithUTF8String:model_label] : @"Local AI";
    NSString *a = arch_label  ? [NSString stringWithUTF8String:arch_label]  : @"macOS";
    g_ui.modelBadge.stringValue = [NSString stringWithFormat:@"%@ · %@", m, a];
}
