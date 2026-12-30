import AppKit
import WooferMenuBarKit

/// The card shown while an agent speaks: the menu bar's cone, twice the
/// size and moving with the voice, over the agent's place on a chip of
/// smoked glass, in the top right corner until you drag it elsewhere, over
/// everything and every Space. It takes clicks but never the keyboard, nor
/// comes in front as an app would.
final class SpeakerPanel {
    private let panel: NSPanel
    private let view = SpeakerView()
    /// The press on the card, until it is let go or the card hidden.
    private var drag: SpeakerCardDrag?

    /// Told as the pointer comes over the card and leaves it.
    var onHover: (Bool) -> Void = { _ in }
    /// Told as the card starts to be dragged and as it is dropped.
    var onDrag: (Bool) -> Void = { _ in }
    /// Told as the card is clicked, focusable or not.
    var onClick: () -> Void = {}

    init() {
        panel = NSPanel(
            contentRect: view.frame,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )
        panel.level = .statusBar
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hasShadow = false
        // Set outright, or clicks fall through where nothing is drawn.
        panel.ignoresMouseEvents = false
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        panel.animationBehavior = .none
        panel.appearance = NSAppearance(named: .darkAqua)
        panel.contentView = view
        view.onHover = { [weak self] in self?.onHover($0) }
        view.onClick = { [weak self] in self?.onClick() }
        view.onPress = { [weak self] in self?.pressed(at: $0) }
        view.onMove = { [weak self] in self?.moved(to: $0) }
        view.onRelease = { [weak self] in self?.released() }
    }

    /// The window's number, for `screencapture -l` to take it alone.
    var windowNumber: Int { panel.windowNumber }

    /// Shows the card for `label`, a click on it to be had if `focusable`:
    /// on the screen in use as it appears, then there until it is hidden or
    /// dragged to another, where you last left it.
    func show(label: String, focusable: Bool) {
        view.show(label: label, focusable: focusable)
        let appears = !panel.isVisible
        guard let screen = appears ? Self.screenInUse : panel.screen ?? Self.screenInUse else { return }
        let size = CGSize(width: speakerCardWidth(for: label), height: speakerCardHeight)
        let anchor = SpeakerCardAnchor(stored: UserDefaults.standard.object(forKey: speakerCardPositionKey))
        let frame = drag?.frame(size: size) ?? speakerCardFrame(size: size, at: anchor, in: screen.visibleFrame)
        if appears || frame != panel.frame {
            panel.setFrame(frame, display: true)
        }
        guard appears else { return }
        panel.orderFrontRegardless()
        log("speaker card: shown, window \(panel.windowNumber) at \(Int(frame.minX)),\(Int(frame.minY))")
    }

    /// A level from `/level`, 0 to 1, to move the cone.
    func heard(_ level: Double) {
        view.cone.heard(level)
    }

    func hide() {
        guard panel.isVisible else { return }
        drag = nil
        panel.orderOut(nil)
        view.reset()
        log("speaker card: hidden")
    }

    private func pressed(at pointer: CGPoint) {
        drag = SpeakerCardDrag(from: pointer, on: panel.frame)
    }

    /// Follows the pointer, off a screen's edge too: the card comes back
    /// on as it is dropped.
    private func moved(to pointer: CGPoint) {
        guard var drag else { return }
        let was = drag.moving
        drag.move(to: pointer)
        self.drag = drag
        guard let frame = drag.frame(size: panel.frame.size) else { return }
        panel.setFrameOrigin(frame.origin)
        if !was { onDrag(true) }
    }

    /// Ends a click, or drops the card on the screen under the pointer and
    /// keeps where.
    private func released() {
        guard let drag else { return }
        self.drag = nil
        guard drag.moving else {
            onClick()
            return
        }
        if let visible = (Self.screen(under: drag.pointer) ?? panel.screen)?.visibleFrame {
            let anchor = SpeakerCardAnchor(of: panel.frame, in: visible)
            UserDefaults.standard.set(anchor.stored, forKey: speakerCardPositionKey)
            panel.setFrame(speakerCardFrame(size: panel.frame.size, at: anchor, in: visible), display: true)
            log("speaker card: moved to \(Int(panel.frame.minX)),\(Int(panel.frame.minY))")
        }
        // Dropped, it may have come back on the screen from under the
        // pointer, of which no exit tells.
        view.hover(panel.frame.contains(NSEvent.mouseLocation))
        onDrag(false)
    }

    /// The screen with the window you type in, else the one under the
    /// pointer.
    private static var screenInUse: NSScreen? {
        NSScreen.main ?? screen(under: NSEvent.mouseLocation) ?? NSScreen.screens.first
    }

    private static func screen(under pointer: CGPoint) -> NSScreen? {
        NSScreen.screens.first { NSMouseInRect(pointer, $0.frame, false) }
    }
}

/// What the card holds: the cone over the chip, both centered, and under
/// the pointer, where a click does something, a faint tint behind them.
private final class SpeakerView: NSView {
    private static let chipHeight: CGFloat = 22
    /// Between the cone and the chip, and either side of the chip's label.
    private static let gap: CGFloat = 5
    private static let inset: CGFloat = 9
    /// The least room at the chip's sides.
    private static let margin: CGFloat = 8

    let cone = ConeView()
    var onHover: (Bool) -> Void = { _ in }
    var onClick: () -> Void = {}
    /// A press, its moves and its end, where on the screens the pointer is.
    var onPress: (CGPoint) -> Void = { _ in }
    var onMove: (CGPoint) -> Void = { _ in }
    var onRelease: () -> Void = {}

    private let chip = SpeakerView.glass()
    private let label = NSTextField(labelWithString: "")
    private var focusable = false
    private var hovered = false

    init() {
        super.init(frame: CGRect(x: 0, y: 0, width: speakerCardWidth(for: ""), height: speakerCardHeight))
        label.font = .systemFont(ofSize: 11.5, weight: .regular)
        label.textColor = .white
        label.alignment = .center
        label.lineBreakMode = .byTruncatingTail
        label.maximumNumberOfLines = 1
        for view in [cone, chip, label] { addSubview(view) }
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
    }

    required init?(coder: NSCoder) {
        fatalError("not from a nib")
    }

    func show(label text: String, focusable: Bool) {
        if label.stringValue != text {
            label.stringValue = text
            setAccessibilityLabel("\(text) is speaking")
            needsLayout = true
        }
        if focusable != self.focusable {
            self.focusable = focusable
            if hovered { tint() }
        }
    }

    /// As it is hidden: no exit may come once it is.
    func reset() {
        if hovered {
            hovered = false
            tint()
        }
        cone.reset()
    }

    override func layout() {
        super.layout()
        let content = speakerConeSize + Self.gap + Self.chipHeight
        let bottom = ((bounds.height - content) / 2).rounded()
        let text = label.intrinsicContentSize
        let width = min(ceil(text.width) + 2 * Self.inset, bounds.width - 2 * Self.margin)
        chip.frame = CGRect(x: ((bounds.width - width) / 2).rounded(), y: bottom, width: width, height: Self.chipHeight)
        label.frame = CGRect(
            x: chip.frame.minX + Self.inset - 2, y: bottom + ((Self.chipHeight - text.height) / 2).rounded(),
            width: width - 2 * Self.inset + 4, height: text.height
        )
        // Its view is wider than it, for its shadow.
        cone.frame = CGRect(x: bounds.midX, y: bottom + Self.chipHeight + Self.gap + speakerConeSize / 2, width: 0, height: 0)
            .insetBy(dx: -ConeView.side / 2, dy: -ConeView.side / 2)
    }

    override func draw(_ dirtyRect: NSRect) {
        guard hovered, focusable else { return }
        // Gray, to show over light and dark alike.
        NSColor(white: 0.5, alpha: 0.25).setFill()
        NSBezierPath(roundedRect: bounds, xRadius: 14, yRadius: 14).fill()
    }

    // MARK: The pointer

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    /// The card alone answers, not the label or the glass on it.
    override func hitTest(_ point: NSPoint) -> NSView? {
        frame.contains(point) ? self : nil
    }

    override func mouseEntered(with event: NSEvent) { hover(true) }

    override func mouseExited(with event: NSEvent) { hover(false) }

    override func mouseDown(with event: NSEvent) {
        onPress(window?.convertPoint(toScreen: event.locationInWindow) ?? NSEvent.mouseLocation)
    }

    /// Not where the event says, which is on a window that has moved since.
    override func mouseDragged(with event: NSEvent) { onMove(NSEvent.mouseLocation) }

    override func mouseUp(with event: NSEvent) { onRelease() }

    override func accessibilityPerformPress() -> Bool {
        guard focusable else { return false }
        onClick()
        return true
    }

    func hover(_ hovered: Bool) {
        self.hovered = hovered
        tint()
        onHover(hovered)
    }

    private func tint() {
        (hovered && focusable ? NSCursor.pointingHand : NSCursor.arrow).set()
        needsDisplay = true
    }

    /// The dictation window's glass (`HudPanel`), on the chip.
    private static func glass() -> NSView {
        if #available(macOS 26, *) {
            let glass = NSGlassEffectView()
            glass.style = .clear
            glass.cornerRadius = chipHeight / 2
            glass.tintColor = NSColor.black.withAlphaComponent(0.4)
            return glass
        }
        let effect = NSVisualEffectView()
        effect.material = .hudWindow
        effect.blendingMode = .behindWindow
        effect.state = .active
        effect.wantsLayer = true
        effect.layer?.cornerRadius = chipHeight / 2
        effect.layer?.masksToBounds = true
        return effect
    }
}

/// The cone in an agent's voice, eased as the menu bar's is (`StatusIcon`):
/// frames run, 30 a second, only while it moves, and under reduced motion
/// it holds one size.
private final class ConeView: NSView {
    private static let frame: TimeInterval = 1.0 / 30
    /// The soft shadow that sets it off from a light page.
    private static let shadow: CGFloat = 4
    static let side = speakerConeSize + 4 * shadow

    private var target = 0.0
    private var needle = Ballistics()
    private var shape = speakerCone(level: 0, still: false)
    private var timer: Timer?
    private var last: TimeInterval = 0

    deinit {
        timer?.invalidate()
    }

    func heard(_ level: Double) {
        target = travel(level, agent: true)
        advance(by: 0)
        guard !needle.settled(at: target), timer == nil else { return }
        last = CACurrentMediaTime()
        let timer = Timer(timeInterval: Self.frame, repeats: true) { [weak self] _ in self?.tick() }
        RunLoop.main.add(timer, forMode: .common)
        self.timer = timer
    }

    /// Silent, at once, for the next to speak.
    func reset() {
        target = 0
        needle = Ballistics()
        stop()
        advance(by: 0)
    }

    private func tick() {
        let now = CACurrentMediaTime()
        advance(by: now - last)
        last = now
        if needle.settled(at: target) { stop() }
    }

    private func stop() {
        timer?.invalidate()
        timer = nil
    }

    private func advance(by seconds: TimeInterval) {
        needle.step(toward: target, over: seconds)
        let next = speakerCone(level: needle.value, still: NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
        guard next != shape else { return }
        shape = next
        needsDisplay = true
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let context = NSGraphicsContext.current?.cgContext else { return }
        context.setShadow(offset: .zero, blur: Self.shadow, color: NSColor.black.withAlphaComponent(0.45).cgColor)
        context.translateBy(x: bounds.midX, y: bounds.midY)
        context.scaleBy(x: speakerConeSize / iconSize, y: speakerConeSize / iconSize)
        let icon = CGRect(origin: .zero, size: Icon.size).offsetBy(dx: -iconSize / 2, dy: -iconSize / 2)
        Icon.draw(shape, in: icon, color: Icon.color(shape.tint))
    }
}
