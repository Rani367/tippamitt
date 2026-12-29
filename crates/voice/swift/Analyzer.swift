import AVFoundation
import Speech

/// One of the two on-device modules of SpeechAnalyzer.
///
/// Dictation comes first, because it is the one that uses the vocabulary. SpeechTranscriber takes the
/// words without an error and ignores them, and it knows fewer names. It has no Hebrew and no Arabic, either.
@available(macOS 26.0, *)
private enum Ear {
    case dictation(DictationTranscriber)
    case transcriber(SpeechTranscriber)

    /// Only uses what is installed. Returns nil if that is nothing. `weighed` if it has to tell how sure it is.
    init?(_ locale: Locale, weighed: Bool) async {
        if let known = await DictationTranscriber.supportedLocale(equivalentTo: locale),
            await DictationTranscriber.installedLocales.contains(where: known.isSame)
        {
            self = .dictation(
                DictationTranscriber(
                    locale: known,
                    contentHints: [.shortForm],
                    transcriptionOptions: [.punctuation],
                    reportingOptions: [.volatileResults],
                    attributeOptions: weighed ? [.transcriptionConfidence] : []))
        } else if let known = await SpeechTranscriber.supportedLocale(equivalentTo: locale),
            // AssetInventory.status reports `supported` for languages that already work, so ask the
            // transcriber itself.
            await SpeechTranscriber.installedLocales.contains(where: known.isSame)
        {
            self = .transcriber(
                SpeechTranscriber(
                    locale: known,
                    transcriptionOptions: [],
                    reportingOptions: [.volatileResults, .fastResults],
                    attributeOptions: weighed ? [.transcriptionConfidence] : []))
        } else {
            return nil
        }
    }

    /// The language as macOS has it, installed or not.
    static func known(_ locale: Locale) async -> Locale? {
        if let known = await DictationTranscriber.supportedLocale(equivalentTo: locale) { return known }
        return await SpeechTranscriber.supportedLocale(equivalentTo: locale)
    }

    var module: any SpeechModule {
        switch self {
        case .dictation(let module): module
        case .transcriber(let module): module
        }
    }

    func report(to sink: TextSink, language: Int32) async throws {
        switch self {
        case .dictation(let module):
            for try await result in module.results { sink.send(result.text, result.isFinal, language) }
        case .transcriber(let module):
            for try await result in module.results { sink.send(result.text, result.isFinal, language) }
        }
    }
}

@available(macOS 26.0, *)
extension TextSink {
    fileprivate func send(_ text: AttributedString, _ isFinal: Bool, _ language: Int32) {
        var (sum, letters) = (0.0, 0)
        for run in text.runs {
            guard let confidence = run.transcriptionConfidence else { continue }
            let length = text[run.range].characters.count
            sum += confidence * Double(length)
            letters += length
        }
        let sure = letters == 0 ? unmeasured : Float(sum / Double(letters))
        send(isFinal ? .committed : .tentative, String(text.characters), language: language, sure: sure)
    }
}

extension Locale {
    fileprivate func isSame(_ other: Locale) -> Bool { identifier(.bcp47) == other.identifier(.bcp47) }
}

/// macOS 26 and later. One analyser with an ear for each language, so that all of them hear the same sound.
@available(macOS 26.0, *)
final class AnalyzerUtterance: Utterance {
    private let input: AsyncStream<[Float]>.Continuation
    private let work: Task<Void, Never>

    init(locales: [Locale], vocabulary: [String], sink: TextSink) {
        let (audio, input) = AsyncStream<[Float]>.makeStream()
        self.input = input
        work = Task.detached(priority: .userInitiated) {
            do {
                try await Self.run(locales: locales, vocabulary: vocabulary, audio: audio, sink: sink)
                sink.send(.done)
            } catch {
                sink.send(.failed, error.localizedDescription)
            }
        }
    }

    func feed(_ samples: UnsafeBufferPointer<Float>) { input.yield(Array(samples)) }

    func finish() { input.finish() }

    func cancel() {
        work.cancel()
        input.finish()
    }

    private static func run(locales: [Locale], vocabulary: [String], audio: AsyncStream<[Float]>, sink: TextSink) async throws {
        let ears = await ears(for: locales)
        for (language, _) in ears { sink.send(.present, language: language) }
        let modules = ears.map(\.1.module)
        let format = try await inputFormat(modules)
        let analyzer = analyzer(modules)
        if !vocabulary.isEmpty {
            let context = AnalysisContext()
            context.contextualStrings[.general] = vocabulary
            try await analyzer.setContext(context)
        }
        let results = Task {
            try await withThrowingTaskGroup(of: Void.self) { all in
                for (language, ear) in ears { all.addTask { try await ear.report(to: sink, language: language) } }
                try await all.waitForAll()
            }
        }
        do {
            let buffers = audio.compactMap { samples in
                samples.withUnsafeBufferPointer { pcmBuffer($0, format) }.map { AnalyzerInput(buffer: $0) }
            }
            let end = try await analyzer.analyzeSequence(buffers)
            try Task.checkCancellation()
            guard end != nil else {
                // Without any audio the results never end by themselves.
                results.cancel()
                await analyzer.cancelAndFinishNow()
                return
            }
            try await analyzer.finalizeAndFinishThroughEndOfInput()
            try await results.value
        } catch {
            results.cancel()
            await analyzer.cancelAndFinishNow()
            throw error
        }
    }

    /// Those that are installed, with their places in the list.
    private static func ears(for locales: [Locale]) async -> [(Int32, Ear)] {
        var ears: [(Int32, Ear)] = []
        for (index, locale) in locales.enumerated() {
            if let ear = await Ear(locale, weighed: locales.count > 1) { ears.append((Int32(index), ear)) }
        }
        return ears
    }

    static func prepare(_ locales: [Locale]) async -> Readiness {
        let modules = await ears(for: locales).map(\.1.module)
        guard !modules.isEmpty else {
            guard let first = locales.first else { return .unsupported }
            return await Ear.known(first) == nil ? .unsupported : .missingLanguage
        }
        do {
            let format = try await inputFormat(modules)
            let analyzer = analyzer(modules)
            try await analyzer.prepareToAnalyze(in: format)
            await analyzer.cancelAndFinishNow()
            return .ready
        } catch {
            return .failed
        }
    }

    static func look(up locale: Locale) async -> (Readiness, String) {
        guard let known = await Ear.known(locale) else { return (.unsupported, locale.identifier(.bcp47)) }
        let isReady = await Ear(locale, weighed: false) != nil
        return (isReady ? .ready : .missingLanguage, known.identifier(.bcp47))
    }

    static func install(_ locale: Locale) async -> Readiness {
        let module: any SpeechModule
        let found: Locale
        if let known = await DictationTranscriber.supportedLocale(equivalentTo: locale) {
            (found, module) = (known, DictationTranscriber(locale: known, preset: .shortDictation))
        } else if let known = await SpeechTranscriber.supportedLocale(equivalentTo: locale) {
            (found, module) = (known, SpeechTranscriber(locale: known, preset: .transcription))
        } else {
            return .unsupported
        }
        do {
            // Otherwise macOS may take it away again.
            try await AssetInventory.reserve(locale: found)
            if let request = try await AssetInventory.assetInstallationRequest(supporting: [module]) {
                try await request.downloadAndInstall()
            }
        } catch {
            return .failed
        }
        return await Ear(found, weighed: false) == nil ? .failed : .ready
    }

    private static func analyzer(_ modules: [any SpeechModule]) -> SpeechAnalyzer {
        SpeechAnalyzer(modules: modules, options: .init(priority: .userInitiated, modelRetention: .processLifetime))
    }

    private static func inputFormat(_ modules: [any SpeechModule]) async throws -> AVAudioFormat {
        guard !modules.isEmpty,
            let format = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: modules)
        else {
            throw BridgeError("Speech recognition is not installed for this language.")
        }
        guard format.sampleRate == speechRate, format.channelCount == 1 else {
            throw BridgeError("Speech recognition asked for an audio format that is not supported.")
        }
        return format
    }
}
