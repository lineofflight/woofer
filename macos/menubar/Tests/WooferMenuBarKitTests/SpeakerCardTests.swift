import CoreGraphics
import Foundation
import Testing
@testable import WooferMenuBarKit

private let claude = Speaker(pid: 42, name: "claude-code", project: "/Users/me/woofer")
private let codex = Speaker(pid: 7, name: "codex", project: "/Users/me/notes")

private func speaking(_ speaker: Speaker?, dictating: Bool = false) -> Now {
    Now(n: 1, dictating: dictating, speaking: true, speaker: speaker)
}

private let silent = Now(n: 2, dictating: false, speaking: false)
private let dictating = Now(n: 3, dictating: true, speaking: false)

/// The card shown while an agent speaks: what it says, how big it is and
/// where it goes, and what it asks of woofer.
@Suite struct SpeakerCardTests {
    /// Before woofer says where the agent is: its project, else the folder
    /// it works in, else its name as a title.
    @Test func anAgentIsNamedByItsProjectThenFolderThenName() {
        #expect(speakerFallbackLabel(Speaker(pid: 1, name: "claude", project: "/a/b/woofer", folder: "/a/c")) == "woofer")
        #expect(speakerFallbackLabel(Speaker(pid: 1, name: "claude", folder: "/a/notes/")) == "notes")
        #expect(speakerFallbackLabel(Speaker(pid: 1, name: "claude-code", project: "/")) == "Claude Code")
        #expect(speakerFallbackLabel(Speaker(pid: 1, name: "my_own agent")) == "My Own Agent")
        #expect(speakerFallbackLabel(Speaker(pid: 1, name: "")) == "Agent")
    }

    @Test func theCardIsAsWideAsItsLabelWithinBounds() {
        #expect(speakerCardHeight == 84)
        #expect(speakerCardWidth(for: "") == 104)
        #expect(speakerCardWidth(for: "woofer") == 104)
        #expect(speakerCardWidth(for: "woofer / orchestrator") == 187)
        #expect(speakerCardWidth(for: String(repeating: "w", count: 80)) == 216)
    }

    /// A longer label grows the card to the left: its right and top edges
    /// stay where they were, on a screen left of the main one too.
    @Test(arguments: [CGRect(x: 0, y: 0, width: 1512, height: 944), CGRect(x: -2560, y: 200, width: 2560, height: 1410)])
    func theCardStaysInTheTopRightCornerAsItGrows(visible: CGRect) {
        for label in ["woofer", "woofer / orchestrator"] {
            let size = CGSize(width: speakerCardWidth(for: label), height: speakerCardHeight)
            let frame = speakerCardFrame(size: size, in: visible)
            #expect(frame.size == size)
            #expect(frame.maxX == visible.maxX - 16)
            #expect(frame.maxY == visible.maxY - 54)
        }
    }

    /// Twice the menu bar's size, its lines not twice as heavy.
    @Test func theConeIsScaledWithLighterLines() {
        #expect(speakerConeSize == 40)
        let shape = iconShape(.agentSpeaking(level: 1))
        let cone = speakerCone(level: 1, still: false)
        #expect(cone.driver == shape.driver)
        #expect(cone.rings.map(\.radius) == shape.rings.map(\.radius))
        #expect(cone.rings.map(\.gaps) == shape.rings.map(\.gaps))
        for (ring, was) in zip(cone.rings, shape.rings) {
            #expect(abs(ring.width * 2 - was.width * 1.45) < 1e-9)
        }
    }

    @Test func theConeHoldsOneSizeUnderReducedMotion() {
        #expect(speakerCone(level: 0, still: true) == speakerCone(level: 1, still: true))
        #expect(speakerCone(level: 0, still: false) != speakerCone(level: 1, still: false))
    }

    @Test func wooferIsAskedWhereTheSpeakerIs() {
        let runner = FakeRunner()
        let full = Speaker(pid: 42, name: "claude", project: "/a/woofer", folder: "/a/woofer/src", label: "rig/t3")
        runner.replies["speaker --json --pid 42 --label rig/t3 --name claude --project /a/woofer --folder /a/woofer/src"] = Outcome(status: 0, stdout: #"{"label":"woofer / main","kind":"rex","focusable":true}"#, stderr: "")
        runner.replies["speaker --json --pid 7 --name codex"] = Outcome(status: 0, stdout: #"{"label":"Codex","kind":"none","focusable":false}"#, stderr: "")
        let client = Client(runner: runner)
        #expect(client.speaker(full) == SpeakerPlace(label: "woofer / main", kind: "rex", focusable: true))
        #expect(client.speaker(Speaker(pid: 7, name: "codex")) == SpeakerPlace(label: "Codex", kind: "none", focusable: false))
    }

    /// Nor is a failure reported: the command names the agent's folder.
    @Test func noPlaceIsNilAndUnreported() {
        let runner = FakeRunner()
        runner.replies["speaker --json --pid 7 --name codex"] = Outcome(status: 0, stdout: "not json", stderr: "")
        let client = Client(runner: runner)
        var reported: [String] = []
        client.failed = { reported.append($0) }
        #expect(client.speaker(Speaker(pid: 7, name: "codex")) == nil)
        #expect(client.speaker(Speaker(pid: 8, name: "codex")) == nil)
        #expect(reported.isEmpty)
    }

    @Test func wooferIsAskedToShowTheSpeaker() {
        let runner = FakeRunner()
        runner.replies["focus --pid 42 --label rig/t3"] = Outcome(status: 0, stdout: "", stderr: "")
        let client = Client(runner: runner)
        #expect(client.focus(Speaker(pid: 42, name: "claude", project: "/a/woofer", label: "rig/t3")))
        #expect(!client.focus(Speaker(pid: 7, name: "codex")))
        #expect(runner.calls == [["focus", "--pid", "42", "--label", "rig/t3"], ["focus", "--pid", "7"]])
    }

    @Test func theCardShowsUnlessTurnedOff() {
        #expect(showsSpeakerCardKey == "showSpeakerCard")
        #expect(showsSpeakerCard(nil))
        #expect(showsSpeakerCard(true))
        #expect(!showsSpeakerCard(false))
    }
}

/// When the card shows, and what it says.
@Suite struct SpeakerCardStateTests {
    let place = SpeakerPlace(label: "woofer / main", kind: "rex", focusable: true)

    /// The card for `claude`, speaking, its place known.
    func shown() -> SpeakerCardState {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        state.resolve(speaker: claude, place: place)
        return state
    }

    /// The same, once the agent has said its piece.
    func lingering() -> SpeakerCardState {
        var state = shown()
        _ = state.receive(now: silent, enabled: true)
        return state
    }

    @Test func itShowsAtOnceThenSaysWhere() {
        var state = SpeakerCardState()
        #expect(state.phase == .hidden)
        let asks = state.receive(now: speaking(claude), enabled: true)
        #expect(asks == claude, "its place is asked for")
        #expect(state.phase == .speaking)
        #expect(state.label == "woofer")
        #expect(!state.focusable)
        state.resolve(speaker: claude, place: place)
        #expect(state.label == "woofer / main")
        #expect(state.focusable)
    }

    /// woofer says what it does again for other news, such as a mute.
    @Test func theSameSpeakerIsAskedForOnceATurn() {
        var state = shown()
        let asks = state.receive(now: speaking(claude), enabled: true)
        #expect(asks == nil)
        #expect(state == shown())
    }

    @Test func aPlaceWithNoNameKeepsTheOneShown() {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        state.resolve(speaker: claude, place: SpeakerPlace(label: " ", kind: "app", focusable: true))
        #expect(state.label == "woofer")
        #expect(state.focusable)
    }

    @Test func aLatePlaceForAnotherSpeakerIsIgnored() {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        let asks = state.receive(now: speaking(codex), enabled: true)
        #expect(asks == codex)
        state.resolve(speaker: claude, place: place)
        #expect(state.label == "notes")
        #expect(!state.focusable)
    }

    @Test func aLatePlaceNeverBringsTheCardBack() {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        _ = state.receive(now: speaking(claude, dictating: true), enabled: true)
        state.resolve(speaker: claude, place: place)
        #expect(state.phase == .hidden)
        #expect(!state.focusable)
    }

    /// A short sentence is over before its place is known.
    @Test func aPlaceIsTakenWhileTheCardLingers() {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        _ = state.receive(now: silent, enabled: true)
        state.resolve(speaker: claude, place: place)
        #expect(state.label == "woofer / main")
        #expect(state.phase == .lingering)
    }

    @Test func itLingersThenGoes() {
        #expect(speakerCardLinger == 1.5)
        var state = lingering()
        #expect(state.phase == .lingering)
        #expect(state.label == "woofer / main")
        state.lingerExpired()
        #expect(state.phase == .hidden)
    }

    @Test func itStaysUnderThePointerThenGoesAsThePointerDoes() {
        var state = lingering()
        state.hoverChanged(true)
        state.lingerExpired()
        #expect(state.phase == .lingering)
        state.hoverChanged(false)
        #expect(state.phase == .hidden)
    }

    @Test func thePointerLeavingSoonerLeavesTheRestOfTheLinger() {
        var state = lingering()
        state.hoverChanged(true)
        state.hoverChanged(false)
        #expect(state.phase == .lingering)
        state.lingerExpired()
        #expect(state.phase == .hidden)
    }

    /// One turn's expiry, held by the pointer, is not the next's.
    @Test func speakingAgainStartsTheLingerAfresh() {
        var state = lingering()
        state.hoverChanged(true)
        state.lingerExpired()
        let asks = state.receive(now: speaking(claude), enabled: true)
        #expect(asks == claude, "it may have moved since")
        #expect(state.phase == .speaking)
        #expect(state.label == "woofer / main", "no flash of the fallback")
        state.hoverChanged(false)
        #expect(state.phase == .speaking)
        _ = state.receive(now: silent, enabled: true)
        #expect(state.phase == .lingering)
    }

    @Test func aLateExpiryNeverHidesASpeaker() {
        var state = shown()
        state.lingerExpired()
        #expect(state == shown())
    }

    @Test func dictationSettingsAndNoWooferHideItAtOnce() {
        for var state in [shown(), lingering()] {
            _ = state.receive(now: dictating, enabled: true)
            #expect(state.phase == .hidden)
        }
        for now in [speaking(claude), silent] {
            var state = shown()
            let asks = state.receive(now: now, enabled: false)
            #expect(asks == nil)
            #expect(state.phase == .hidden)
        }
        for var state in [shown(), lingering()] {
            _ = state.receive(now: nil, enabled: true)
            #expect(state.phase == .hidden)
        }
    }

    /// Hidden under the pointer, no exit may come: the next card starts
    /// with none over it.
    @Test func aHiddenCardForgetsThePointer() {
        var state = lingering()
        state.hoverChanged(true)
        _ = state.receive(now: dictating, enabled: true)
        _ = state.receive(now: speaking(claude), enabled: true)
        _ = state.receive(now: silent, enabled: true)
        state.lingerExpired()
        #expect(state.phase == .hidden)
    }

    @Test func aNewSpeakerTakesALingeringCard() {
        var state = lingering()
        let asks = state.receive(now: speaking(codex), enabled: true)
        #expect(asks == codex)
        #expect(state.phase == .speaking)
        #expect(state.label == "notes")
        #expect(!state.focusable)
    }

    /// Speech with nobody to name, as `woofer say` typed by hand.
    @Test func speechWithNoSpeakerShowsNothing() {
        var state = SpeakerCardState()
        let asks = state.receive(now: speaking(nil), enabled: true)
        #expect(asks == nil)
        #expect(state.phase == .hidden)
        state = shown()
        _ = state.receive(now: speaking(nil), enabled: true)
        #expect(state.phase == .lingering)
    }

    @Test func aClickShowsTheSpeakerAndHidesTheCard() {
        for var state in [shown(), lingering()] {
            let clicked = state.clicked()
            #expect(clicked == claude)
            #expect(state.phase == .hidden)
        }
    }

    @Test func aClickWithNowhereToGoDoesNothing() {
        var state = SpeakerCardState()
        _ = state.receive(now: speaking(claude), enabled: true)
        let clicked = state.clicked()
        #expect(clicked == nil)
        #expect(state.phase == .speaking)
    }

    /// The rest of what the agent you clicked says does not bring the card
    /// back; its next turn does, and so does another agent.
    @Test func aClickedCardStaysAwayForTheTurn() {
        var state = shown()
        _ = state.clicked()
        let again = state.receive(now: speaking(claude), enabled: true)
        #expect(again == nil)
        #expect(state.phase == .hidden)
        var other = state
        _ = other.receive(now: speaking(codex), enabled: true)
        #expect(other.phase == .speaking)
        _ = state.receive(now: silent, enabled: true)
        _ = state.receive(now: speaking(claude), enabled: true)
        #expect(state.phase == .speaking)
    }
}
