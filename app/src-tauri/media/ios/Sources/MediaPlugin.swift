import AVFoundation
import MediaPlayer
import Tauri
import UIKit

struct ListenArgs: Decodable {
  let channel: Channel
}

struct ItemArgs: Decodable {
  let token: UInt64
  let url: String
  let title: String
  let artist: String
  let album: String?
  let artworkUrl: String?
  let durationMs: UInt64?
}

struct LoadArgs: Decodable {
  let item: ItemArgs
  let startMs: UInt64
  let autoplay: Bool
}

struct NextArgs: Decodable {
  let item: ItemArgs?
}

struct SkipArgs: Decodable {
  let autoplay: Bool
}

struct SeekArgs: Decodable {
  let positionMs: UInt64
}

struct BarsArgs: Decodable {
  let dark: Bool
}

/// Lagu di antrean AVPlayer beserta keterangannya untuk layar kunci.
private final class TrackItem: AVPlayerItem {
  let info: ItemArgs

  init?(_ info: ItemArgs) {
    guard let url = URL(string: info.url) else { return nil }
    self.info = info
    super.init(asset: AVURLAsset(url: url), automaticallyLoadedAssetKeys: nil)
  }
}

/// Pemutar iOS. AVQueuePlayer memegang lagu sekarang dan berikutnya, jadi pergantian lagu tetap jalan
/// saat layar mati; antrean lengkapnya ada di Rust. Semua akses terjadi di thread utama.
class MediaPlugin: Plugin {
  private let player = AVQueuePlayer()
  private var channel: Channel?
  private var observers: [NSKeyValueObservation] = []
  private var ended = false
  private var failure: String?
  /// Dijeda sistem karena telepon atau alarm, dan boleh dilanjutkan setelahnya.
  private var resumeAfterInterruption = false
  private var artwork: (url: String, image: MPMediaItemArtwork)?

  override init() {
    super.init()
    DispatchQueue.main.async { self.prepare() }
  }

  // MARK: Perintah dari Rust

  @objc public func listen(_ invoke: Invoke) throws {
    channel = try invoke.parseArgs(ListenArgs.self).channel
    invoke.resolve()
  }

  @objc public func load(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(LoadArgs.self)
    run(invoke) {
      guard let item = TrackItem(args.item) else {
        self.failure = "stream_unavailable"
        return self.reportState()
      }
      self.failure = nil
      self.ended = false
      self.player.removeAllItems()
      self.player.insert(item, after: nil)
      if args.startMs > 0 { item.seek(to: Self.time(args.startMs), completionHandler: nil) }
      self.setPlaying(args.autoplay)
      self.updateNowPlaying()
    }
  }

  @objc public func setNext(_ invoke: Invoke) throws {
    let next = try invoke.parseArgs(NextArgs.self).item
    run(invoke) {
      for item in self.player.items().dropFirst() { self.player.remove(item) }
      if let next = next, let item = TrackItem(next), let current = self.player.currentItem {
        self.player.insert(item, after: current)
      }
    }
  }

  @objc public func skipToNext(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SkipArgs.self)
    run(invoke) {
      self.player.advanceToNextItem()
      self.setPlaying(args.autoplay)
    }
  }

  @objc public func play(_ invoke: Invoke) { run(invoke) { self.setPlaying(true) } }

  @objc public func pause(_ invoke: Invoke) { run(invoke) { self.setPlaying(false) } }

  @objc public func seek(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(SeekArgs.self)
    run(invoke) { self.seek(to: Self.time(args.positionMs)) }
  }

  @objc public func stop(_ invoke: Invoke) {
    run(invoke) {
      self.player.pause()
      self.player.removeAllItems()
      MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
    }
  }

  /// Teks bilah status mengikuti gaya antarmuka jendela.
  @objc public func setDarkBars(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(BarsArgs.self)
    run(invoke) {
      let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
      for window in scenes.flatMap({ $0.windows }) { window.overrideUserInterfaceStyle = args.dark ? .dark : .light }
    }
  }

  /// Perintah langsung dijawab; hasilnya terlihat dari laporan status.
  private func run(_ invoke: Invoke, _ action: @escaping () -> Void) {
    DispatchQueue.main.async(execute: action)
    invoke.resolve()
  }

  // MARK: Pemutar

  private var current: TrackItem? { player.currentItem as? TrackItem }

  private static func time(_ milliseconds: UInt64) -> CMTime {
    CMTime(value: CMTimeValue(milliseconds), timescale: 1000)
  }

  private static func milliseconds(_ time: CMTime) -> UInt64? {
    guard time.isNumeric, time.seconds >= 0 else { return nil }
    return UInt64(time.seconds * 1000)
  }

  private func setPlaying(_ playing: Bool) {
    if playing {
      try? AVAudioSession.sharedInstance().setActive(true)
      player.play()
    } else {
      player.pause()
    }
    reportState()
  }

  private func seek(to time: CMTime) {
    player.seek(to: time, toleranceBefore: .zero, toleranceAfter: .positiveInfinity) { _ in
      DispatchQueue.main.async {
        self.updateNowPlaying()
        self.reportState()
      }
    }
  }

  private func prepare() {
    try? AVAudioSession.sharedInstance().setCategory(.playback, mode: .default)
    observers = [
      player.observe(\.timeControlStatus) { [weak self] _, _ in
        DispatchQueue.main.async { self?.reportState(); self?.updateNowPlaying() }
      },
      player.observe(\.currentItem) { [weak self] _, _ in
        DispatchQueue.main.async { self?.reportState(); self?.updateNowPlaying() }
      },
    ]
    player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 1), queue: .main) { [weak self] _ in
      self?.reportState()
    }
    let center = NotificationCenter.default
    center.addObserver(self, selector: #selector(itemEnded(_:)), name: .AVPlayerItemDidPlayToEndTime, object: nil)
    center.addObserver(self, selector: #selector(itemFailed(_:)), name: .AVPlayerItemFailedToPlayToEndTime, object: nil)
    center.addObserver(self, selector: #selector(interrupted(_:)), name: AVAudioSession.interruptionNotification, object: nil)
    center.addObserver(self, selector: #selector(routeChanged(_:)), name: AVAudioSession.routeChangeNotification, object: nil)
    prepareRemoteCommands()
  }

  @objc private func itemEnded(_ notification: Notification) {
    // Bila ada lagu berikutnya, AVQueuePlayer pindah sendiri.
    ended = player.items().count <= 1
    reportState()
  }

  @objc private func itemFailed(_ notification: Notification) {
    fail(notification.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error)
  }

  private func fail(_ error: Error?) {
    let status = current?.errorLog()?.events.last?.errorStatusCode
    switch (status, (error as NSError?)?.domain) {
    case (401?, _), (403?, _), (410?, _): failure = "expired"
    case (_, NSURLErrorDomain?): failure = "network"
    default: failure = "stream_unavailable"
    }
    reportState()
  }

  @objc private func interrupted(_ notification: Notification) {
    guard let raw = notification.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
      let type = AVAudioSession.InterruptionType(rawValue: raw)
    else { return }
    DispatchQueue.main.async {
      switch type {
      case .began:
        self.resumeAfterInterruption = self.player.timeControlStatus != .paused
        self.setPlaying(false)
      case .ended:
        let options = AVAudioSession.InterruptionOptions(
          rawValue: notification.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
        if self.resumeAfterInterruption && options.contains(.shouldResume) { self.setPlaying(true) }
        self.resumeAfterInterruption = false
      @unknown default: break
      }
    }
  }

  /// Headphone dicabut: berhenti, jangan tiba-tiba berbunyi dari speaker.
  @objc private func routeChanged(_ notification: Notification) {
    guard let raw = notification.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
      AVAudioSession.RouteChangeReason(rawValue: raw) == .oldDeviceUnavailable
    else { return }
    DispatchQueue.main.async { self.setPlaying(false) }
  }

  // MARK: Layar kunci dan headset

  private func prepareRemoteCommands() {
    let commands = MPRemoteCommandCenter.shared()
    commands.playCommand.addTarget { [weak self] _ in self?.setPlaying(true); return .success }
    commands.pauseCommand.addTarget { [weak self] _ in self?.setPlaying(false); return .success }
    commands.togglePlayPauseCommand.addTarget { [weak self] _ in
      guard let self = self else { return .commandFailed }
      self.setPlaying(self.player.timeControlStatus == .paused)
      return .success
    }
    commands.nextTrackCommand.addTarget { [weak self] _ in self?.send(RemoteEvent(type: "next")); return .success }
    commands.previousTrackCommand.addTarget { [weak self] _ in self?.send(RemoteEvent(type: "previous")); return .success }
    commands.changePlaybackPositionCommand.addTarget { [weak self] event in
      guard let event = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
      self?.seek(to: CMTime(seconds: event.positionTime, preferredTimescale: 1000))
      return .success
    }
  }

  private func updateNowPlaying() {
    guard let item = current else { return }
    var info: [String: Any] = [
      MPMediaItemPropertyTitle: item.info.title,
      MPMediaItemPropertyArtist: item.info.artist,
      MPNowPlayingInfoPropertyElapsedPlaybackTime: player.currentTime().seconds,
      MPNowPlayingInfoPropertyPlaybackRate: player.timeControlStatus == .playing ? 1.0 : 0.0,
    ]
    info[MPMediaItemPropertyAlbumTitle] = item.info.album
    info[MPMediaItemPropertyPlaybackDuration] = item.info.durationMs.map { Double($0) / 1000 }
    if let url = item.info.artworkUrl {
      if artwork?.url == url { info[MPMediaItemPropertyArtwork] = artwork?.image } else { loadArtwork(url) }
    }
    MPNowPlayingInfoCenter.default().nowPlayingInfo = info
  }

  private func loadArtwork(_ address: String) {
    guard let url = URL(string: address) else { return }
    URLSession.shared.dataTask(with: url) { [weak self] data, _, _ in
      guard let data = data, let image = UIImage(data: data) else { return }
      DispatchQueue.main.async {
        guard let self = self, self.current?.info.artworkUrl == address else { return }
        self.artwork = (address, MPMediaItemArtwork(boundsSize: image.size) { _ in image })
        self.updateNowPlaying()
      }
    }.resume()
  }

  // MARK: Laporan ke Rust

  private func send<Event: Encodable>(_ event: Event) {
    try? channel?.send(event)
  }

  private func reportState() {
    if let item = player.currentItem, item.status == .failed, failure == nil { return fail(item.error) }
    send(
      StateEvent(
        token: current?.info.token ?? 0,
        playing: player.timeControlStatus != .paused,
        buffering: player.timeControlStatus == .waitingToPlayAtSpecifiedRate,
        ended: ended,
        positionMs: Self.milliseconds(player.currentTime()) ?? 0,
        durationMs: player.currentItem.flatMap { Self.milliseconds($0.duration) },
        error: failure))
  }
}

/// Bentuknya sama dengan `Event` di media/src/lib.rs.
private struct StateEvent: Encodable {
  var type = "state"
  let token: UInt64
  let playing: Bool
  let buffering: Bool
  let ended: Bool
  let positionMs: UInt64
  let durationMs: UInt64?
  let error: String?
}

private struct RemoteEvent: Encodable {
  let type: String
}

@_cdecl("init_plugin_nada_media")
func initPlugin() -> Plugin {
  return MediaPlugin()
}
