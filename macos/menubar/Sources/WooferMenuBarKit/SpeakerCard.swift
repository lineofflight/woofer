import Foundation

/// Where the agent speaking is, as `woofer speaker --json` says: what to
/// call the place, what kind it is, `rex`, `herdr`, `app` or `none`, and
/// whether `woofer focus` can show it.
public struct SpeakerPlace: Equatable, Decodable {
    public let label: String
    public let kind: String
    public let focusable: Bool

    public init(label: String, kind: String, focusable: Bool) {
        self.label = label
        self.kind = kind
        self.focusable = focusable
    }
}

extension Client {
    /// `woofer speaker --json` for `speaker`, even once it has gone quiet.
    /// Nil when woofer does not say, which is not reported: the arguments
    /// name your folders, and the card has a label without it.
    public func speaker(_ speaker: Speaker) -> SpeakerPlace? {
        var arguments = ["speaker", "--json"] + target(speaker) + ["--name", speaker.name]
        arguments += speaker.project.map { ["--project", $0] } ?? []
        arguments += speaker.folder.map { ["--folder", $0] } ?? []
        let outcome = runner.run(arguments)
        guard outcome.status == 0 else { return nil }
        return try? JSONDecoder().decode(SpeakerPlace.self, from: Data(outcome.stdout.utf8))
    }

    /// `woofer focus` for `speaker`: whether its pane or app was shown.
    public func focus(_ speaker: Speaker) -> Bool {
        runner.run(["focus"] + target(speaker)).status == 0
    }

    private func target(_ speaker: Speaker) -> [String] {
        ["--pid", String(speaker.pid)] + (speaker.label.map { ["--label", $0] } ?? [])
    }
}

/// What the card calls `speaker` until woofer says where it is: its
/// project, else the folder it works in, else its name as a title, Claude
/// Code for claude-code.
public func speakerFallbackLabel(_ speaker: Speaker) -> String {
    for path in [speaker.project, speaker.folder] {
        if let name = path?.split(separator: "/").last {
            return String(name)
        }
    }
    let words = speaker.name.split { $0 == "-" || $0 == "_" || $0.isWhitespace }
    return words.isEmpty ? "Agent" : words.map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined(separator: " ")
}

/// The card's height, the cone over its label; its width fits the label.
public let speakerCardHeight: CGFloat = 84

/// How long the card stays once the agent has said its piece, so one
/// short sentence leaves time to click it.
public let speakerCardLinger: TimeInterval = 1.5

/// How wide the card is for `label`, within bounds: longer is cut short.
public func speakerCardWidth(for label: String) -> CGFloat {
    min(216, max(104, (44 + Double(label.count) * 6.8).rounded(.up)))
}

/// How far the card keeps from a screen's edges.
private let speakerCardMargin: CGFloat = 16

/// Where the card goes on a screen, `visible` less its menu bar and Dock,
/// until you move it: in the top right corner, 16 points off the edge, so
/// it grows to the left, and 54 off the top, clear of an app's toolbar.
public func speakerCardFrame(size: CGSize, in visible: CGRect) -> CGRect {
    CGRect(x: visible.maxX - speakerCardMargin - size.width, y: visible.maxY - 54 - size.height, width: size.width, height: size.height)
}

/// Where the menu bar keeps where you left the card.
public let speakerCardPositionKey = "speakerCardPosition"

/// Where you left the card, as how far across and up the room it has to
/// move in on its screen, 0 to 1, so it fits any other: at 1 across its
/// right edge stays as its label changes, at 0 its left, at 0.5 its middle.
public struct SpeakerCardAnchor: Equatable {
    public let rx: CGFloat
    public let ry: CGFloat

    /// Held within 0 to 1, which keeps the card on the screen.
    public init(rx: CGFloat, ry: CGFloat) {
        self.rx = min(1, max(0, rx))
        self.ry = min(1, max(0, ry))
    }

    /// For the card left at `frame` on a screen, `visible` less its menu
    /// bar and Dock.
    public init(of frame: CGRect, in visible: CGRect) {
        let room = speakerCardRoom(size: frame.size, in: visible)
        self.init(
            rx: room.width > 0 ? (frame.minX - room.minX) / room.width : 0,
            ry: room.height > 0 ? (frame.minY - room.minY) / room.height : 0
        )
    }

    /// From what the defaults hold: nil unless you have moved the card.
    public init?(stored: Any?) {
        guard let stored = stored as? [String: Double], let rx = stored["rx"], let ry = stored["ry"],
              rx.isFinite, ry.isFinite
        else { return nil }
        self.init(rx: rx, ry: ry)
    }

    /// For the defaults to hold.
    public var stored: [String: Double] { ["rx": rx, "ry": ry] }
}

/// Where the card's bottom left corner may be on a screen.
private func speakerCardRoom(size: CGSize, in visible: CGRect) -> CGRect {
    CGRect(
        x: visible.minX + speakerCardMargin, y: visible.minY + speakerCardMargin,
        width: max(0, visible.width - 2 * speakerCardMargin - size.width),
        height: max(0, visible.height - 2 * speakerCardMargin - size.height)
    )
}

/// Where the card goes on a screen for `anchor`, on whole points; where it
/// starts if you never moved it.
public func speakerCardFrame(size: CGSize, at anchor: SpeakerCardAnchor?, in visible: CGRect) -> CGRect {
    guard let anchor else { return speakerCardFrame(size: size, in: visible) }
    let room = speakerCardRoom(size: size, in: visible)
    let origin = CGPoint(x: (room.minX + anchor.rx * room.width).rounded(), y: (room.minY + anchor.ry * room.height).rounded())
    return CGRect(origin: origin, size: size)
}

/// A press on the card, which drags it once the pointer is more than 4
/// points from where it began, and until then is a click. In the screens'
/// own coordinates, as the card moves under the pointer.
public struct SpeakerCardDrag: Equatable {
    private static let threshold: CGFloat = 4

    public private(set) var pointer: CGPoint
    /// Whether it drags the card, brought back to where it began or not.
    public private(set) var moving = false
    private let start: CGPoint
    /// Where on the card it is held, 0 to 1 across and up: it stays under
    /// the pointer as its label changes.
    private let grip: CGPoint

    public init(from pointer: CGPoint, on frame: CGRect) {
        self.pointer = pointer
        start = pointer
        grip = CGPoint(x: (pointer.x - frame.minX) / frame.width, y: (pointer.y - frame.minY) / frame.height)
    }

    public mutating func move(to pointer: CGPoint) {
        self.pointer = pointer
        if hypot(pointer.x - start.x, pointer.y - start.y) > Self.threshold { moving = true }
    }

    /// Where the card goes, on whole points; nil while it is not dragged.
    public func frame(size: CGSize) -> CGRect? {
        guard moving else { return nil }
        let origin = CGPoint(x: (pointer.x - grip.x * size.width).rounded(), y: (pointer.y - grip.y * size.height).rounded())
        return CGRect(origin: origin, size: size)
    }
}

/// The side of the card's cone, in points.
public let speakerConeSize: Double = 40

/// The card's cone for a voice that has moved it to `level`, `still` under
/// reduced motion, in the icon's own points, to be drawn at `speakerConeSize`:
/// its lines are 1.45 times the icon's there, not twice, which reads heavy.
public func speakerCone(level: Double, still: Bool) -> IconShape {
    let state = WooferIconState.agentSpeaking(level: level)
    let shape = iconShape(still ? steady(state) : state)
    let lighter = 1.45 * iconSize / speakerConeSize
    let rings = shape.rings.map {
        IconRing(radius: $0.radius, width: $0.width * lighter, opacity: $0.opacity, gaps: $0.gaps)
    }
    return IconShape(tint: shape.tint, opacity: shape.opacity, driver: shape.driver, driverOpacity: shape.driverOpacity, pause: nil, rings: rings, slash: 0)
}

/// Where the menu bar keeps whether the card shows while an agent speaks:
/// its own setting, as the dictation window's is.
public let showsSpeakerCardKey = "showSpeakerCard"

/// Whether the card shows, from what the defaults hold: on unless turned
/// off.
public func showsSpeakerCard(_ stored: Any?) -> Bool {
    stored as? Bool ?? true
}

/// Whether the card shows: while an agent speaks, and a moment after.
public enum SpeakerCardPhase: Equatable {
    case hidden, speaking, lingering
}

/// The card as woofer's news, the pointer and the clock have it. Whoever
/// shows it starts `speakerCardLinger` as it comes to `lingering`, and
/// calls `lingerExpired` at its end.
public struct SpeakerCardState: Equatable {
    public private(set) var phase = SpeakerCardPhase.hidden
    /// Who the card is for; nil while hidden.
    public private(set) var speaker: Speaker?
    public private(set) var label = ""
    /// Whether a click shows the speaker: not until woofer says so.
    public private(set) var focusable = false
    private var hovered = false
    private var dragging = false
    /// Whether the linger ended under the pointer or mid-drag, either of
    /// which holds the card.
    private var expired = false
    /// Who was clicked, whose card stays away for the rest of its turn.
    private var clickedSpeaker: Speaker?

    public init() {}

    /// Follows what woofer is doing, nil when it does not answer, and the
    /// setting. A dictation hides the card, as what agents say waits for
    /// it. Returns whose place to ask for, as a turn starts: the card
    /// shows meanwhile.
    public mutating func receive(now: Now?, enabled: Bool) -> Speaker? {
        let speaking = now?.speaking == true ? now?.speaker : nil
        if speaking != clickedSpeaker { clickedSpeaker = nil }
        guard let now, enabled, !now.dictating else {
            hide()
            return nil
        }
        guard let speaking else {
            if phase == .speaking {
                phase = .lingering
                expired = false
            }
            return nil
        }
        guard speaking != clickedSpeaker, phase != .speaking || speaking != speaker else { return nil }
        if speaking != speaker {
            speaker = speaking
            label = speakerFallbackLabel(speaking)
            focusable = false
        }
        phase = .speaking
        return speaking
    }

    /// Takes where `speaker` is, unless the card is another's by now, or
    /// hidden.
    public mutating func resolve(speaker: Speaker, place: SpeakerPlace) {
        guard phase != .hidden, speaker == self.speaker else { return }
        let named = oneLine(place.label)
        if !named.isEmpty { label = named }
        focusable = place.focusable
    }

    /// The pointer came over the card, or left it.
    public mutating func hoverChanged(_ hovered: Bool) {
        self.hovered = hovered
        hideIfLetGo()
    }

    /// The card started to be dragged, or was dropped.
    public mutating func dragChanged(_ dragging: Bool) {
        self.dragging = dragging
        hideIfLetGo()
    }

    /// The linger is over: the card goes, or waits for the pointer to, or
    /// for a drag to end.
    public mutating func lingerExpired() {
        guard phase == .lingering else { return }
        expired = true
        hideIfLetGo()
    }

    /// The card was clicked: returns who to show, the card hidden, or nil
    /// when woofer cannot.
    public mutating func clicked() -> Speaker? {
        guard phase != .hidden, focusable, let speaker else { return nil }
        if phase == .speaking { clickedSpeaker = speaker }
        hide()
        return speaker
    }

    private mutating func hideIfLetGo() {
        if phase == .lingering, expired, !hovered, !dragging { hide() }
    }

    private mutating func hide() {
        let clicked = clickedSpeaker
        self = SpeakerCardState()
        clickedSpeaker = clicked
    }
}
