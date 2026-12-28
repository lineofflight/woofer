import Foundation

/// One line of the dropdown, as the app draws it.
public enum MenuEntry: Equatable {
    /// Speech, a title over a line saying how it is, beside a switch that
    /// runs `woofer unmute` or `mute`.
    case speech(SpeechSwitch)
    /// What dictation waits for; clicking it opens Settings' You tab, where
    /// it is granted.
    case permissions(title: String)
    /// A dictation; clicking it copies it, as `woofer history copy <number>`.
    case dictation(number: Int, label: String)
    /// Forget every dictation kept, as `woofer history clear`.
    case deleteHistory
    case separator
    /// A line that says something and does nothing.
    case disabled(String)
    /// Starts Live Mode when it `turnsOn`, else stops it, as `woofer live
    /// on` or `off`.
    case live(title: String, turnsOn: Bool, enabled: Bool)
    case settings
    /// Check for Updates…, which Sparkle answers.
    case checkForUpdates(enabled: Bool)
    case quit
}

/// What the You tab's Dictation switch shows: whether it is on, whether
/// it can be flipped, and a line under it when there is more to say.
/// The rest of the tab is grayed out while it is off.
public struct DictationSwitch: Equatable {
    public let on: Bool
    public let enabled: Bool
    public let note: String?

    public init(on: Bool, enabled: Bool, note: String?) {
        self.on = on
        self.enabled = enabled
        self.note = note
    }
}

/// The switch for `status`, nil when `woofer status` did not answer, while
/// `turning` it on or off, or nil when nothing is: on while dictation is on
/// or on its way, held while `woofer dictation on` or `off` runs. What
/// dictation waits for is left to the Permissions under it, when they say.
public func dictationSwitch(status: Status?, turning: Bool?) -> DictationSwitch {
    guard let status, status.running else {
        return DictationSwitch(on: false, enabled: false, note: "Woofer is not running.")
    }
    if let turning {
        return DictationSwitch(on: turning, enabled: false, note: turning ? "Turning on…" : "Turning off…")
    }
    let note: String? = switch status.dictation {
    case .starting: "Starting…"
    case .waiting: waitingNote(status.grants)
    case .failed: "It could not start; woofer status says why."
    case .on, .off: nil
    }
    return DictationSwitch(on: status.dictation.isOn, enabled: true, note: note)
}

/// Why dictation waits, when the Permissions do not say: the grants not
/// known, or all there, which the daemon cannot see until it starts again.
private func waitingNote(_ grants: Grants?) -> String? {
    guard let grants else { return "Waiting for macOS's permission." }
    return grants.missing ? nil : "Start Woofer again to use its new permissions."
}

/// The Speech switch at the top of the dropdown: whether it is on,
/// whether it can be flipped, and the line under its title.
public struct SpeechSwitch: Equatable {
    public let on: Bool
    public let enabled: Bool
    public let subtitle: String

    public init(on: Bool, enabled: Bool, subtitle: String) {
        self.on = on
        self.enabled = enabled
        self.subtitle = subtitle
    }
}

/// The switch for `status`, nil when `woofer status` did not answer, while
/// `turning` it on or off, or nil when nothing is: on unless agents are
/// muted, and while `woofer unmute` or `mute` runs, already showing what it
/// was flipped to, never grayed out: they are so quick that it would only
/// flash. Woofer not running or not answering is said once, further down
/// the dropdown, not here.
public func speechSwitch(status: Status?, turning: Bool?) -> SpeechSwitch {
    guard let status, status.running else {
        return SpeechSwitch(on: false, enabled: false, subtitle: "Off")
    }
    if let turning {
        return SpeechSwitch(on: turning, enabled: true, subtitle: turning ? "On" : "Muted")
    }
    guard status.muted else {
        return SpeechSwitch(on: true, enabled: true, subtitle: "On")
    }
    return SpeechSwitch(on: false, enabled: true, subtitle: status.mutedUntil.map { "Muted until \($0)" } ?? "Muted")
}

/// Live Mode's line for `status`: stops it while it is on, else starts
/// it, which only dictation being on allows.
private func liveLine(status: Status?) -> MenuEntry {
    guard let status, status.running, status.dictation == .on else {
        return .live(title: "Start Live Mode", turnsOn: true, enabled: false)
    }
    return .live(title: status.live ? "Stop Live Mode" : "Start Live Mode", turnsOn: !status.live, enabled: true)
}

/// What the dropdown shows for `status`, nil when `woofer status` did not
/// answer, and `history`: Speech's switch, held while `turningSpeech` it
/// on or off; what to grant, while dictation waits for it, named as
/// `macOS27` does or as before; a line saying what clicking one does, the
/// dictations, newest first, and Delete All History; `pending`, what an
/// action still running is doing, such as `starting live mode…`; a line
/// saying why when woofer is not running or `woofer status` did not
/// answer; Start or Stop Live Mode, disabled unless dictation is on; then
/// Settings, Check for Updates…, disabled unless the app can now,
/// `updates`, and Quit. Dictation's switch is on Settings' You tab.
public func menuEntries(status: Status?, history: [Dictation], pending: String? = nil, turningSpeech: Bool? = nil, updates: Bool = false, macOS27: Bool = false) -> [MenuEntry] {
    var entries: [MenuEntry] = [.speech(speechSwitch(status: status, turning: turningSpeech)), .separator]
    if let status, status.dictation == .waiting {
        entries.append(contentsOf: [.permissions(title: permissionsTitle(status.grants, macOS27: macOS27)), .separator])
    }
    if !history.isEmpty {
        entries.append(contentsOf: [.disabled("Add to clipboard"), .separator])
        entries.append(contentsOf: history.map { .dictation(number: $0.number, label: menuLabel($0.text)) })
        entries.append(contentsOf: [.separator, .deleteHistory, .separator])
    }
    if let pending {
        entries.append(.disabled(pending))
    }
    if status?.running != true {
        entries.append(.disabled(status == nil ? "Can't reach Woofer" : "Woofer is not running"))
    }
    entries.append(liveLine(status: status))
    entries.append(contentsOf: [.separator, .settings, .checkForUpdates(enabled: updates), .quit])
    return entries
}

/// One step from the dropdown as drawn to what it is to show, `at` being
/// where the line is once the steps before are done.
public enum MenuChange: Equatable {
    case remove(at: Int)
    case insert(MenuEntry, at: Int)
    /// The line stays, showing something else.
    case update(MenuEntry, at: Int)
}

/// The steps, in order, that take the dropdown from `before` to `after`,
/// leaving every line that is in both alone: drawn afresh, an open menu
/// flashes.
public func menuChanges(from before: [MenuEntry], to after: [MenuEntry]) -> [MenuChange] {
    var lines = before
    var changes: [MenuChange] = []
    // Removals come first, from the bottom, then insertions, from the top.
    for change in after.difference(from: before, by: sameLine) {
        switch change {
        case .remove(let at, _, _):
            lines.remove(at: at)
            changes.append(.remove(at: at))
        case .insert(let at, let entry, _):
            lines.insert(entry, at: at)
            changes.append(.insert(entry, at: at))
        }
    }
    for (at, (was, now)) in zip(lines, after).enumerated() where was != now {
        changes.append(.update(now, at: at))
    }
    return changes
}

/// Whether `was` can become `now` in place: the same line, whatever it
/// says, but for one that only says something, which is what it says.
private func sameLine(_ was: MenuEntry, _ now: MenuEntry) -> Bool {
    switch (was, now) {
    case (.speech, .speech), (.permissions, .permissions), (.live, .live), (.checkForUpdates, .checkForUpdates): true
    case (.dictation(let was, _), .dictation(let now, _)): was == now
    default: was == now
    }
}

/// The status once `woofer mute` or `unmute` has answered the switch
/// flipped: `muted` or not, unless it `failed`, so the switch is free
/// again at once, not after the next read of the status.
public func answered(_ status: Status?, muted: Bool, failed: Bool) -> Status? {
    failed ? status : status?.with(muted: muted)
}
