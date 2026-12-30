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
        #expect(speakerCardWidth(for: "woofer/orchestrator") == 174)
        #expect(speakerCardWidth(for: String(repeating: "w", count: 80)) == 216)
    }

    /// Clear of an app's toolbar at the top. A longer label grows the card
    /// to the left: its right and top edges stay where they were, on a
    /// screen left of the main one too.
    @Test(arguments: [CGRect(x: 0, y: 0, width: 1512, height: 944), CGRect(x: -2560, y: 200, width: 2560, height: 1410)])
    func theCardStaysInTheTopRightCornerAsItGrows(visible: CGRect) {
        for label in ["woofer", "woofer/orchestrator"] {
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
        runner.replies["speaker --json --pid 42 --label rig/t3 --name claude --project /a/woofer --folder /a/woofer/src"] = Outcome(status: 0, stdout: #"{"label":"woofer/main","kind":"rex","focusable":true}"#, stderr: "")
        runner.replies["speaker --json --pid 7 --name codex"] = Outcome(status: 0, stdout: #"{"label":"Codex","kind":"none","focusable":false}"#, stderr: "")
        let client = Client(runner: runner)
        #expect(client.speaker(full) == SpeakerPlace(label: "woofer/main", kind: "rex", focusable: true))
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

/// Where the card goes once you have moved it, and how a drag moves it.
@Suite struct SpeakerCardPositionTests {
    let visible = CGRect(x: 0, y: 0, width: 1512, height: 944)
    /// Left of the main screen, and larger.
    let other = CGRect(x: -2560, y: 200, width: 2560, height: 1410)
    let narrow = CGSize(width: 104, height: 84)
    let wide = CGSize(width: 174, height: 84)

    @Test func aCardNeverMovedIsWhereItStarts() {
        #expect(speakerCardFrame(size: narrow, at: nil, in: visible) == speakerCardFrame(size: narrow, in: visible))
    }

    /// 16 points off the edges, `ry` going up as the screen's y does.
    @Test func theAnchorSpansTheScreenLessAMargin() {
        let low = speakerCardFrame(size: narrow, at: SpeakerCardAnchor(rx: 0, ry: 0), in: other)
        #expect(low == CGRect(x: -2544, y: 216, width: 104, height: 84))
        let high = speakerCardFrame(size: narrow, at: SpeakerCardAnchor(rx: 1, ry: 1), in: other)
        #expect(high == CGRect(x: -120, y: 1510, width: 104, height: 84))
    }

    @Test func aWiderLabelGrowsTheCardAwayFromTheNearerEdge() {
        func frames(_ rx: CGFloat) -> (CGRect, CGRect) {
            let anchor = SpeakerCardAnchor(rx: rx, ry: 0.5)
            return (speakerCardFrame(size: narrow, at: anchor, in: visible), speakerCardFrame(size: wide, at: anchor, in: visible))
        }
        let (left, leftGrown) = frames(0)
        #expect(left.minX == leftGrown.minX)
        let (right, rightGrown) = frames(1)
        #expect(right.maxX == rightGrown.maxX)
        let (middle, middleGrown) = frames(0.5)
        #expect(middle.midX == middleGrown.midX)
        #expect(middle.minY == middleGrown.minY)
    }

    @Test func aCardIsPutBackWhereItWasLeft() {
        let left = CGRect(x: 300, y: 611, width: 104, height: 84)
        let anchor = SpeakerCardAnchor(of: left, in: visible)
        #expect(speakerCardFrame(size: narrow, at: anchor, in: visible) == left)
    }

    @Test func aCardLeftOffTheScreenComesBackOnIt() {
        #expect(SpeakerCardAnchor(of: CGRect(x: -70, y: 930, width: 104, height: 84), in: visible) == SpeakerCardAnchor(rx: 0, ry: 1))
        #expect(SpeakerCardAnchor(of: CGRect(x: 1480, y: -40, width: 104, height: 84), in: visible) == SpeakerCardAnchor(rx: 1, ry: 0))
    }

    @Test func anAnchorKeepsTheCardOnEveryScreen() {
        let anchor = SpeakerCardAnchor(of: CGRect(x: -900, y: 1200, width: 174, height: 84), in: other)
        for visible in [visible, other, CGRect(x: 0, y: 0, width: 640, height: 400)] {
            let frame = speakerCardFrame(size: wide, at: anchor, in: visible)
            #expect(visible.insetBy(dx: 16, dy: 16).contains(frame))
        }
    }

    /// No room to move in is no division by none.
    @Test func aScreenNoLargerThanTheCardStillPlacesIt() {
        let tiny = CGRect(x: 0, y: 0, width: 136, height: 100)
        let anchor = SpeakerCardAnchor(of: CGRect(x: 5, y: 5, width: 104, height: 84), in: tiny)
        #expect((0...1).contains(anchor.rx) && (0...1).contains(anchor.ry))
        #expect(speakerCardFrame(size: narrow, at: anchor, in: tiny).origin == CGPoint(x: 16, y: 16))
    }

    @Test func theAnchorIsKeptInTheDefaults() {
        #expect(speakerCardPositionKey == "speakerCardPosition")
        let anchor = SpeakerCardAnchor(rx: 0.25, ry: 0.75)
        #expect(anchor.stored == ["rx": 0.25, "ry": 0.75])
        #expect(SpeakerCardAnchor(stored: anchor.stored) == anchor)
        #expect(SpeakerCardAnchor(stored: ["rx": 7.0, "ry": -7.0]) == SpeakerCardAnchor(rx: 1, ry: 0))
        for bad: Any? in [nil, "left", ["rx": 0.5], ["rx": Double.nan, "ry": 0.5]] {
            #expect(SpeakerCardAnchor(stored: bad) == nil)
        }
    }

    @Test func aPressThatHardlyMovesIsAClick() {
        var drag = SpeakerCardDrag(from: CGPoint(x: 350, y: 640), on: CGRect(origin: CGPoint(x: 300, y: 600), size: narrow))
        drag.move(to: CGPoint(x: 354, y: 640))
        #expect(!drag.moving)
        #expect(drag.frame(size: narrow) == nil)
        drag.move(to: CGPoint(x: 353, y: 643))
        #expect(drag.moving, "as the crow flies")
    }

    @Test func aDraggedCardFollowsThePointer() {
        var drag = SpeakerCardDrag(from: CGPoint(x: 350, y: 640), on: CGRect(origin: CGPoint(x: 300, y: 600), size: narrow))
        drag.move(to: CGPoint(x: -500, y: 900))
        #expect(drag.pointer == CGPoint(x: -500, y: 900))
        #expect(drag.frame(size: narrow) == CGRect(origin: CGPoint(x: -550, y: 860), size: narrow))
    }

    @Test func aDragBroughtBackIsNoClick() {
        let frame = CGRect(origin: CGPoint(x: 300, y: 600), size: narrow)
        var drag = SpeakerCardDrag(from: CGPoint(x: 350, y: 640), on: frame)
        drag.move(to: CGPoint(x: 400, y: 640))
        drag.move(to: CGPoint(x: 350, y: 640))
        #expect(drag.moving)
        #expect(drag.frame(size: narrow) == frame)
    }

    /// Its place comes mid-drag: the card grows about the pointer.
    @Test func aCardThatGrowsMidDragStaysUnderThePointer() throws {
        var drag = SpeakerCardDrag(from: CGPoint(x: 352, y: 642), on: CGRect(origin: CGPoint(x: 300, y: 600), size: narrow))
        drag.move(to: CGPoint(x: 800, y: 500))
        let frame = try #require(drag.frame(size: wide))
        #expect(frame == CGRect(x: 713, y: 458, width: 174, height: 84))
    }
}

/// When the card shows, and what it says.
@Suite struct SpeakerCardStateTests {
    let place = SpeakerPlace(label: "woofer/main", kind: "rex", focusable: true)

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
        #expect(state.label == "woofer/main")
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
        #expect(state.label == "woofer/main")
        #expect(state.phase == .lingering)
    }

    @Test func itLingersThenGoes() {
        #expect(speakerCardLinger == 1.5)
        var state = lingering()
        #expect(state.phase == .lingering)
        #expect(state.label == "woofer/main")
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

    /// A fast drag may leave the pointer off the card.
    @Test func itStaysWhileDraggedThenGoesOnceLetGo() {
        var state = lingering()
        state.hoverChanged(true)
        state.dragChanged(true)
        state.hoverChanged(false)
        state.lingerExpired()
        #expect(state.phase == .lingering)
        state.dragChanged(false)
        #expect(state.phase == .hidden)
    }

    @Test func lettingGoUnderThePointerOrSoonerKeepsIt() {
        var state = lingering()
        state.dragChanged(true)
        state.dragChanged(false)
        #expect(state.phase == .lingering, "the rest of the linger")
        state.hoverChanged(true)
        state.dragChanged(true)
        state.lingerExpired()
        state.dragChanged(false)
        #expect(state.phase == .lingering, "the pointer holds it")
        state.hoverChanged(false)
        #expect(state.phase == .hidden)
    }

    /// Hidden mid-drag, by a dictation, the next card starts let go.
    @Test func aHiddenCardForgetsTheDrag() {
        var state = lingering()
        state.dragChanged(true)
        _ = state.receive(now: dictating, enabled: true)
        #expect(state.phase == .hidden)
        _ = state.receive(now: speaking(claude), enabled: true)
        _ = state.receive(now: silent, enabled: true)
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
        #expect(state.label == "woofer/main", "no flash of the fallback")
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
