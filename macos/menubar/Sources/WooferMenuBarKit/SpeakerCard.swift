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

/// Where the card goes on a screen, `visible` less its menu bar and Dock:
/// in the top right corner, 16 points off the edge, so it grows to the
/// left, and 54 off the top, clear of an app's toolbar.
public func speakerCardFrame(size: CGSize, in visible: CGRect) -> CGRect {
    CGRect(x: visible.maxX - 16 - size.width, y: visible.maxY - 54 - size.height, width: size.width, height: size.height)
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
    /// Whether the linger ended under the pointer, which holds the card.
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
        if !hovered, phase == .lingering, expired { hide() }
    }

    /// The linger is over: the card goes, or waits for the pointer to.
    public mutating func lingerExpired() {
        guard phase == .lingering else { return }
        expired = true
        if !hovered { hide() }
    }

    /// The card was clicked: returns who to show, the card hidden, or nil
    /// when woofer cannot.
    public mutating func clicked() -> Speaker? {
        guard phase != .hidden, focusable, let speaker else { return nil }
        if phase == .speaking { clickedSpeaker = speaker }
        hide()
        return speaker
    }

    private mutating func hide() {
        let clicked = clickedSpeaker
        self = SpeakerCardState()
        clickedSpeaker = clicked
    }
}
