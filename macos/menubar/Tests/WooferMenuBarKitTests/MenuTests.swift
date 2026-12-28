import Foundation
import Testing
@testable import WooferMenuBarKit

@Suite struct MenuTests {
    func status(running: Bool = true, muted: Bool = false, dictation: DictationState = .on, live: Bool = false, mutedUntil: String? = nil, grants: Grants? = nil) -> Status {
        Status(running: running, muted: muted, dictation: dictation, live: live, mutedUntil: mutedUntil, grants: grants)
    }

    let on = MenuEntry.speech(SpeechSwitch(on: true, enabled: true, subtitle: "On"))
    let startLive = MenuEntry.live(title: "Start Live Mode", turnsOn: true, enabled: true)
    let noLive = MenuEntry.live(title: "Start Live Mode", turnsOn: true, enabled: false)

    let two = [
        Dictation(number: 1, at: 2, ago: "just now", text: "fix the test"),
        Dictation(number: 2, at: 1, ago: "4 min ago", text: "run it again"),
    ]

    /// Dictation's switch is on Settings' You tab, not here.
    @Test func speechComesFirstThenHistoryThenLiveModeThenSettingsAndQuit() {
        let entries = menuEntries(status: status(), history: two)
        #expect(entries == [
            on,
            .separator,
            .disabled("Add to clipboard"),
            .separator,
            .dictation(number: 1, label: "fix the test"),
            .dictation(number: 2, label: "run it again"),
            .separator,
            .deleteHistory,
            .separator,
            startLive,
            .separator,
            .settings,
            .checkForUpdates(enabled: false),
            .quit,
        ])
    }

    /// Whether or not woofer runs: the app updates itself.
    @Test func updatesAreCheckedForOnlyWhenTheAppCan() {
        for status in [status(), status(running: false), nil] {
            #expect(menuEntries(status: status, history: [], updates: true).suffix(2) == [.checkForUpdates(enabled: true), .quit])
            #expect(menuEntries(status: status, history: [], updates: false).suffix(2) == [.checkForUpdates(enabled: false), .quit])
        }
    }

    @Test func noHistoryShowsNothingOfIt() {
        let entries = menuEntries(status: status(), history: [])
        #expect(entries.prefix(3) == [on, .separator, startLive])
    }

    @Test func aLabelIsTheDictationOnOneLineCutShort() {
        let long = Dictation(number: 1, at: 0, ago: "", text: String(repeating: "word ", count: 20))
        let entries = menuEntries(status: status(), history: [long])
        guard case .dictation(_, let label) = entries[4] else {
            Issue.record("no dictation")
            return
        }
        #expect(label.count == 50)
        #expect(label.hasSuffix("…"))
    }

    /// Stopped, or `woofer status` not answering: each says which.
    @Test func notRunningOrNotAnsweringDisablesLiveModeAndSaysSo() {
        for (status, line) in [(status(running: false), "Woofer is not running"), (nil, "Can't reach Woofer")] {
            let entries = menuEntries(status: status, history: two)
            #expect(entries[9] == .disabled(line))
            #expect(entries[10] == noLive)
            #expect(entries.suffix(4) == [.separator, .settings, .checkForUpdates(enabled: false), .quit])
        }
    }

    @Test func anActionStillRunningShowsAsALineAboveLiveMode() {
        let entries = menuEntries(status: status(), history: two, pending: "deleting the history…")
        #expect(entries[8] == .separator)
        #expect(entries[9] == .disabled("deleting the history…"))
        #expect(entries[10] == startLive)
        let none = menuEntries(status: status(), history: [], pending: "starting live mode…")
        #expect(none[2] == .disabled("starting live mode…"))
    }

    /// You's switch: on while dictation is on or on its way, the rest of the
    /// tab grayed out while it is off.
    @Test func theDictationSwitchFollowsDictation() {
        #expect(dictationSwitch(status: status(dictation: .on), turning: nil) == DictationSwitch(on: true, enabled: true, note: nil))
        #expect(dictationSwitch(status: status(dictation: .off), turning: nil) == DictationSwitch(on: false, enabled: true, note: nil))
        #expect(dictationSwitch(status: status(dictation: .starting), turning: nil).on)
        #expect(dictationSwitch(status: status(dictation: .starting), turning: nil).note == "Starting…")
    }

    /// The rows under it say what is missing, so it says nothing then.
    @Test func itSaysWhatDictationWaitsForOrWhyItStopped() {
        let missing = Grants(accessibility: false, microphone: .notAsked)
        #expect(dictationSwitch(status: status(dictation: .waiting, grants: missing), turning: nil) == DictationSwitch(on: true, enabled: true, note: nil))
        let unknown = dictationSwitch(status: status(dictation: .waiting), turning: nil)
        #expect(unknown == DictationSwitch(on: true, enabled: true, note: "Waiting for macOS's permission."))
        let both = Grants(accessibility: true, microphone: .granted)
        #expect(dictationSwitch(status: status(dictation: .waiting, grants: both), turning: nil).note == "Start Woofer again to use its new permissions.")
        let failed = dictationSwitch(status: status(dictation: .failed), turning: nil)
        #expect(!failed.on && failed.enabled)
        #expect(failed.note == "It could not start; woofer status says why.")
    }

    @Test func itWaitsWhileTurning() {
        #expect(dictationSwitch(status: status(dictation: .off), turning: true) == DictationSwitch(on: true, enabled: false, note: "Turning on…"))
        #expect(dictationSwitch(status: status(dictation: .on), turning: false) == DictationSwitch(on: false, enabled: false, note: "Turning off…"))
    }

    @Test func notRunningItIsOffAndSaysSo() {
        for status in [status(running: false), nil] {
            #expect(dictationSwitch(status: status, turning: nil) == DictationSwitch(on: false, enabled: false, note: "Woofer is not running."))
        }
    }

    /// Speech's switch, at the top: on while agents are heard, the line
    /// under it saying until when they are not, as a mute by an agent or
    /// `woofer mute` may have an end.
    @Test func theSpeechSwitchIsOnUnlessMuted() {
        #expect(speechSwitch(status: status(), turning: nil) == SpeechSwitch(on: true, enabled: true, subtitle: "On"))
        #expect(speechSwitch(status: status(muted: true), turning: nil) == SpeechSwitch(on: false, enabled: true, subtitle: "Muted"))
        #expect(speechSwitch(status: status(muted: true, mutedUntil: "14:30"), turning: nil) == SpeechSwitch(on: false, enabled: true, subtitle: "Muted until 14:30"))
        #expect(menuEntries(status: status(muted: true), history: two).first == .speech(SpeechSwitch(on: false, enabled: true, subtitle: "Muted")))
    }

    /// It is speech's alone: dictation off or waiting leaves it be.
    @Test func theSpeechSwitchNeedsNoDictation() {
        for state in [DictationState.off, .starting, .waiting, .failed] {
            #expect(menuEntries(status: status(dictation: state), history: []).first == on, "\(state)")
        }
    }

    /// Never grayed out meanwhile: it would flash, as woofer answers at
    /// once.
    @Test func theSpeechSwitchShowsWhereItIsTurningAtFullStrength() {
        #expect(speechSwitch(status: status(muted: true, mutedUntil: "14:30"), turning: true) == SpeechSwitch(on: true, enabled: true, subtitle: "On"))
        #expect(speechSwitch(status: status(), turning: false) == SpeechSwitch(on: false, enabled: true, subtitle: "Muted"))
        let entries = menuEntries(status: status(), history: [], turningSpeech: false)
        #expect(entries.first == .speech(SpeechSwitch(on: false, enabled: true, subtitle: "Muted")))
    }

    /// Why is said once, on the line below, not under Speech too.
    @Test func notRunningOrNotAnsweringSpeechIsJustOff() {
        let held = SpeechSwitch(on: false, enabled: false, subtitle: "Off")
        for (status, line) in [(status(running: false), "Woofer is not running"), (nil, "Can't reach Woofer")] {
            #expect(speechSwitch(status: status, turning: nil) == held)
            #expect(speechSwitch(status: status, turning: true) == held)
            #expect(menuEntries(status: status, history: []).prefix(4) == [.speech(held), .separator, .disabled(line), noLive])
        }
    }

    /// Muted or unmuted by an agent or `woofer mute`, with the menu open:
    /// the menu changes in the switch alone.
    @Test func speechMutedElsewhereChangesTheSwitchAlone() {
        let before = menuEntries(status: status(), history: two)
        let after = menuEntries(status: status(muted: true, mutedUntil: "14:30"), history: two)
        #expect(menuChanges(from: before, to: after) == [
            .update(.speech(SpeechSwitch(on: false, enabled: true, subtitle: "Muted until 14:30")), at: 0),
        ])
    }

    @Test func nothingChangedLeavesTheMenuAlone() {
        let entries = menuEntries(status: status(), history: two)
        #expect(menuChanges(from: entries, to: entries).isEmpty)
    }

    @Test func theFirstTimeEveryLineIsInserted() {
        let entries = menuEntries(status: status(), history: two)
        #expect(menuChanges(from: [], to: entries) == entries.enumerated().map { .insert($1, at: $0) })
    }

    @Test func liveModeAndUpdatesChangeInPlace() {
        let before = menuEntries(status: status(), history: [])
        let after = menuEntries(status: status(live: true), history: [], updates: true)
        #expect(menuChanges(from: before, to: after) == [
            .update(.live(title: "Stop Live Mode", turnsOn: false, enabled: true), at: 2),
            .update(.checkForUpdates(enabled: true), at: 5),
        ])
    }

    @Test func whatToGrantChangesInPlace() {
        let before = menuEntries(status: status(dictation: .waiting, grants: Grants(accessibility: false, microphone: .notAsked)), history: two)
        let after = menuEntries(status: status(dictation: .waiting, grants: Grants(accessibility: true, microphone: .notAsked)), history: two)
        #expect(menuChanges(from: before, to: after) == [
            .update(.permissions(title: "Grant Microphone permission…"), at: 2),
        ])
    }

    /// Dictations are numbered from the newest, so a new one moves each
    /// text down a line: the lines stay, and one is added under them.
    @Test func aNewDictationRetitlesTheLinesAndAddsOne() {
        let three = [
            Dictation(number: 1, at: 3, ago: "just now", text: "ship it"),
            Dictation(number: 2, at: 2, ago: "1 min ago", text: "fix the test"),
            Dictation(number: 3, at: 1, ago: "5 min ago", text: "run it again"),
        ]
        let changes = menuChanges(from: menuEntries(status: status(), history: two), to: menuEntries(status: status(), history: three))
        #expect(changes == [
            .insert(.dictation(number: 3, label: "run it again"), at: 6),
            .update(.dictation(number: 1, label: "ship it"), at: 4),
            .update(.dictation(number: 2, label: "fix the test"), at: 5),
        ])
    }

    @Test func aPendingLineComesAndGoesAlone() {
        let idle = menuEntries(status: status(), history: two)
        let busy = menuEntries(status: status(), history: two, pending: "starting live mode…")
        #expect(menuChanges(from: idle, to: busy) == [.insert(.disabled("starting live mode…"), at: 9)])
        #expect(menuChanges(from: busy, to: idle) == [.remove(at: 9)])
    }

    /// Whatever the menu was, the changes made in order give what it is
    /// to be, no line inserted or removed that is in both, and Speech's
    /// never: a click on it as the menu opens would be lost with it.
    @Test func theChangesMadeInOrderGiveTheNewMenu() {
        var menus: [[MenuEntry]] = []
        for status in [status(), status(muted: true, live: true), status(dictation: .waiting), status(running: false), nil] {
            for history in [[], Array(two.prefix(1)), two] {
                for pending in [nil, "deleting the history…", "starting woofer…"] {
                    menus.append(menuEntries(status: status, history: history, pending: pending, updates: pending == nil))
                }
            }
        }
        for before in menus {
            for after in menus {
                var menu = before
                var inserted: [MenuEntry] = []
                var removed: [MenuEntry] = []
                for change in menuChanges(from: before, to: after) {
                    switch change {
                    case .remove(let at): removed.append(menu.remove(at: at))
                    case .insert(let entry, let at):
                        inserted.append(entry)
                        menu.insert(entry, at: at)
                    case .update(let entry, let at): menu[at] = entry
                    }
                }
                #expect(menu == after)
                #expect(!inserted.contains { removed.contains($0) })
                for entry in inserted + removed {
                    if case .speech = entry { Issue.record("Speech's line did not stay") }
                }
            }
        }
    }

    /// Flipped, the switch is held until `woofer mute` or `unmute`
    /// answers, then free again at once, where it was flipped to, unless
    /// that failed: not after the next read of the status.
    @Test func theSpeechSwitchIsFreeOnceWooferAnswers() {
        let timed = status(muted: true, mutedUntil: "14:30")
        #expect(answered(timed, muted: false, failed: false) == status())
        #expect(answered(status(), muted: true, failed: false) == status(muted: true))
        #expect(answered(timed, muted: true, failed: false) == status(muted: true), "without an end now")
        #expect(answered(timed, muted: false, failed: true) == timed)
        #expect(answered(nil, muted: true, failed: false) == nil)
    }

    /// Live Mode is a line that says what clicking it does.
    @Test func theLiveLineStartsOrStopsLiveMode() {
        #expect(menuEntries(status: status(), history: [])[2] == startLive)
        #expect(menuEntries(status: status(live: true), history: [])[2] == .live(title: "Stop Live Mode", turnsOn: false, enabled: true))
    }

    @Test func liveModeWaitsForDictation() {
        for state in [DictationState.off, .starting, .waiting, .failed] {
            #expect(menuEntries(status: status(dictation: state, live: true), history: []).suffix(5).first == noLive, "\(state)")
        }
    }

    /// Turned on or off by the key or `woofer live`, as `woofer now`
    /// says, with the menu open: the status changes in that alone, and
    /// the line follows.
    @Test func liveModeTurnedElsewhereChangesItsLine() {
        let now = status(muted: true, mutedUntil: "14:30").with(live: true)
        #expect(now == status(muted: true, live: true, mutedUntil: "14:30"))
        #expect(menuEntries(status: now, history: []).contains(.live(title: "Stop Live Mode", turnsOn: false, enabled: true)))
    }

    /// While dictation waits, a line under Speech names what it waits
    /// for, and opens You.
    @Test func waitingForPermissionsOffersToGrantThem() {
        let cases: [(Grants?, macOS27: Bool, title: String)] = [
            (Grants(accessibility: true, microphone: .notAsked), false, "Grant Microphone permission…"),
            (Grants(accessibility: true, microphone: .denied), true, "Grant Microphone permission…"),
            (Grants(accessibility: false, microphone: .granted), false, "Grant Accessibility permission…"),
            (Grants(accessibility: false, microphone: .granted), true, "Grant Device Control & Data Access…"),
            (Grants(accessibility: false, microphone: .notAsked), true, "Grant dictation permissions…"),
            (nil, false, "Grant dictation permissions…"),
            // All there, but not seen yet: You says what to do.
            (Grants(accessibility: true, microphone: .granted), false, "Check dictation permissions…"),
        ]
        for (grants, macOS27, title) in cases {
            let waiting = status(dictation: .waiting, grants: grants)
            let entries = menuEntries(status: waiting, history: two, macOS27: macOS27)
            #expect(entries.prefix(5) == [on, .separator, .permissions(title: title), .separator, .disabled("Add to clipboard")])
        }
    }

    @Test func onlyWaitingOffersToGrantPermissions() {
        let missing = Grants(accessibility: false, microphone: .denied)
        for state in [DictationState.off, .starting, .on, .failed] {
            for entry in menuEntries(status: status(dictation: state, grants: missing), history: two) {
                if case .permissions = entry { Issue.record("offered while \(state)") }
            }
        }
    }
}
