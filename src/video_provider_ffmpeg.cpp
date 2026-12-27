// Copyright (c) 2010-2013, Thomas Goyne <plorkyeran@aegisub.org>
//
// Permission to use, copy, modify, and distribute this software for any
// purpose with or without fee is hereby granted, provided that the above
// copyright notice and this permission notice appear in all copies.
//
// THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
// WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
// MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
// ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
// WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
// ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
// OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
//
// Aegisub Project http://www.aegisub.org/

/// @file video_provider_ffmpeg.cpp
/// @brief velnosub Faz 3 (P3.2) — ffmpeg tabanlı video sağlayıcı (mobil kol)
/// @ingroup video_input
///
/// FFmpeg 6.1 statik kitaplıklarıyla (build-ffmpeg.sh çıktısı) kare-doğru
/// okuma: tam PTS ve ana kare dizini + tek kare önbellek.
/// Aegisub çekirdek arayüzüne (AGI_CORE) wx'siz derlenir; masa kolunda bu
/// dosya hiç derlenmez (-Dvelnosub_mobile kapısı).

#ifdef WITH_VELNOSUB_FFMPEG
#include <filesystem>

extern "C" {
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/pixdesc.h>
#include <libswscale/swscale.h>
}

#include "include/aegisub/video_provider.h"
#include "video_frame.h"

#include <libaegisub/background_runner.h>
#include <libaegisub/exception.h>
#include <libaegisub/fs.h>
#include <libaegisub/vfr.h>

#include <algorithm>
#include <cstdint>
#include <memory>
#include <limits>
#include <string>
#include <vector>

namespace {
class FFmpegVideoProvider final : public VideoProvider {
	/// Konteyner ve kod akışı
	AVFormatContext *fmt = nullptr;
	AVCodecContext *codec_ctx = nullptr;
	int stream_idx = -1;
	int width = 0;
	int height = 0;
	double dar = 0.0;
	agi::vfr::Framerate fps;

	/// ycbcr → BGRA ölçekleyici
	SwsContext *scaler = nullptr;
	/// Videonun renk matrisi ve aralığı (belirtilmemişse boyuttan tahmin edilir)
	int color_space = AGI_CS_UNSPECIFIED;
	int color_range = AGI_CR_UNSPECIFIED;

	/// arama durumu: her karenin PTS'i (akış time_base) sırayla birikir
	std::vector<int64_t> frame_pts;
	std::vector<int> keyframes;
	bool exact_pts = true;
	/// decoder konumu: son çözümlü karenin numarası (-1 = hiç çözülmedi)
	int cur_frame_no = -1;
	/// frame_buf'un karşılığı (tek karelik önbellek)
	int buf_no = -1;
	std::vector<unsigned char> frame_buf;
	AVFrame *cur_frame = nullptr;

	/// bir sonraki çözümlü kareyi al (parser döngüsü); true = kare hazır
	bool step_decode(int64_t &pts_out) {
		bool got = false;
		while (!got) {
			int rr = avcodec_receive_frame(codec_ctx, cur_frame);
			if (rr == 0) {
				got = true;
				pts_out = cur_frame->best_effort_timestamp != AV_NOPTS_VALUE
				              ? cur_frame->best_effort_timestamp
				              : cur_frame->pts;
				break;
			}
			if (rr == AVERROR_EOF) break;
			if (rr != AVERROR(EAGAIN))
				throw VideoDecodeError("ffmpeg video provider: kod çözme hatası");

			AVPacket *pkt = av_packet_alloc();
			if (!pkt)
				throw VideoDecodeError("ffmpeg video provider: paket tamponu yok");
			rr = av_read_frame(fmt, pkt);
			if (rr < 0) {
				av_packet_free(&pkt);
				if (avcodec_send_packet(codec_ctx, nullptr) >= 0) continue;
				return false; // son
			}
			if (pkt->stream_index == stream_idx && avcodec_send_packet(codec_ctx, pkt) < 0) {
				av_packet_free(&pkt);
				throw VideoDecodeError("ffmpeg video provider: paket gönderilemedi");
			}
			av_packet_free(&pkt);
		}
		return got;
	}

	void seek_to(int64_t timestamp) {
		if (av_seek_frame(fmt, stream_idx, timestamp, AVSEEK_FLAG_BACKWARD) < 0)
			throw VideoDecodeError("ffmpeg video provider: konuma gidilemedi");
		avcodec_flush_buffers(codec_ctx);
		av_frame_unref(cur_frame);
		cur_frame_no = buf_no = -1;
	}

	void rewind() {
		auto start = fmt->streams[stream_idx]->start_time;
		seek_to(start == AV_NOPTS_VALUE ? 0 : start);
	}

	/// Nominal kare hızı (akışın bildirdiği); sabit kare hızı denetimi için.
	AVRational nominal_fps{0, 1};

	/// İlerleme göstergesi için akış süresi (ms); bilinmiyorsa 0.
	int64_t stream_duration_ms() const {
		AVStream *st = fmt->streams[stream_idx];
		if (st->duration != AV_NOPTS_VALUE && st->duration > 0)
			return av_rescale_q(st->duration, st->time_base, {1, 1000});
		if (fmt->duration != AV_NOPTS_VALUE && fmt->duration > 0)
			return av_rescale_q(fmt->duration, {1, AV_TIME_BASE}, {1, 1000});
		return 0;
	}

	/// Son işlenen karenin sunum zamanını akış süresine oranlayıp bildirir.
	void report_progress(agi::ProgressSink *progress, int64_t total_ms, int64_t pts) const {
		if (!progress || total_ms <= 0 || pts == AV_NOPTS_VALUE) return;
		AVStream *st = fmt->streams[stream_idx];
		const int64_t first = st->start_time != AV_NOPTS_VALUE ? st->start_time : 0;
		int64_t done = av_rescale_q(pts - first, st->time_base, {1, 1000});
		done = done < 0 ? 0 : (done > total_ms ? total_ms : done);
		progress->SetProgress(done, total_ms);
	}

	/// Hızlı yol: kare dizinini yalnız paketleri okuyarak kurar, hiç kare
	/// çözmez (zaman damgası ve anahtar kare bilgisi pakette zaten var; Aegisub'ın
	/// FFMS2 dizinleyicisi de böyle çalışır). Yalnız bir paketin bir kareye
	/// karşılık geldiği H.264 ve HEVC için açıktır. Sonuç güvenilir değilse
	/// (PTS eksik/yinelenen, kare sayısı akışın bildirdiğiyle uyuşmuyor, çözücünün
	/// ilk karesi dizinle eşleşmiyor) `false` döner ve çağıran tam çözümlü yola geçer.
	bool index_by_packets(agi::ProgressSink *progress, int64_t total_ms) {
		AVStream *st = fmt->streams[stream_idx];
		const AVCodecID id = st->codecpar->codec_id;
		if (id != AV_CODEC_ID_H264 && id != AV_CODEC_ID_HEVC) return false;

		struct Entry { int64_t pts; bool key; };
		std::vector<Entry> entries;
		AVPacket *pkt = av_packet_alloc();
		if (!pkt) return false;
		bool ok = true;
		try {
			while (ok && av_read_frame(fmt, pkt) >= 0) {
				if (pkt->stream_index == stream_idx && !(pkt->flags & AV_PKT_FLAG_DISCARD)) {
					if (progress && progress->IsCancelled())
						throw agi::UserCancelException("video dizinleme iptal edildi");
					if (pkt->pts == AV_NOPTS_VALUE ||
					    entries.size() >= static_cast<size_t>(std::numeric_limits<int>::max())) {
						ok = false;
					} else {
						entries.push_back({pkt->pts, (pkt->flags & AV_PKT_FLAG_KEY) != 0});
						if ((entries.size() & 255) == 0) report_progress(progress, total_ms, pkt->pts);
					}
				}
				av_packet_unref(pkt);
			}
		} catch (...) {
			av_packet_free(&pkt);
			throw;
		}
		av_packet_free(&pkt);

		if (!ok || entries.empty()) { rewind(); return false; }
		std::stable_sort(entries.begin(), entries.end(),
		                 [](Entry const &a, Entry const &b) { return a.pts < b.pts; });
		for (size_t i = 1; i < entries.size(); ++i)
			if (entries[i].pts == entries[i - 1].pts) { rewind(); return false; }
		if (st->nb_frames > 0 && st->nb_frames != static_cast<int64_t>(entries.size())) {
			rewind();
			return false;
		}
		// Doğrulama: çözücünün ürettiği ilk kare dizindeki ilk kareyle aynı olmalı
		// (örneğin HEVC'de çözücünün atladığı öncü RASL kareleri burada yakalanır).
		rewind();
		int64_t first_decoded = AV_NOPTS_VALUE;
		if (!step_decode(first_decoded) || first_decoded != entries.front().pts) {
			rewind();
			return false;
		}
		rewind();

		frame_pts.clear();
		keyframes.clear();
		frame_pts.reserve(entries.size());
		for (size_t i = 0; i < entries.size(); ++i) {
			if (entries[i].key) keyframes.push_back(static_cast<int>(i));
			frame_pts.push_back(entries[i].pts);
		}
		exact_pts = true;
		return true;
	}

	/// Yavaş ama her akışta çalışan yol: tüm kareleri çözerek dizin kurar.
	void index_by_decode(agi::ProgressSink *progress, int64_t total_ms) {
		int64_t pts;
		while (step_decode(pts)) {
			if (progress && progress->IsCancelled())
				throw agi::UserCancelException("video dizinleme iptal edildi");
			if (frame_pts.size() == static_cast<size_t>(std::numeric_limits<int>::max()))
				throw VideoOpenError("ffmpeg video provider: kare dizini çok büyük");
			if (cur_frame->flags & AV_FRAME_FLAG_KEY)
				keyframes.push_back(static_cast<int>(frame_pts.size()));
			if (pts == AV_NOPTS_VALUE || (!frame_pts.empty() && pts <= frame_pts.back()))
				exact_pts = false;
			frame_pts.push_back(pts);
			// Kare başına değil, her 32 karede bir bildir (gereksiz yük olmasın).
			if ((frame_pts.size() & 31) == 0) report_progress(progress, total_ms, pts);
		}
	}

	/// Zaman damgaları nominal kare hızıyla (±1 ms) örtüşüyorsa sabit kare hızıdır.
	/// Bu durumda ms'e yuvarlanmış damgalardan ortalama çıkarmak 24 fps'i 24.001,
	/// 30 fps'i 29.997 gösterirdi; gerçek rasyonel oran korunur.
	bool matches_nominal_fps(std::vector<int> const &times) const {
		if (nominal_fps.num <= 0 || nominal_fps.den <= 0) return false;
		for (size_t i = 0; i < times.size(); ++i) {
			const int64_t expected = av_rescale_q(static_cast<int64_t>(i),
				AVRational{nominal_fps.den, nominal_fps.num}, AVRational{1, 1000});
			const int64_t diff = static_cast<int64_t>(times[i]) - expected;
			if (diff < -1 || diff > 1) return false;
		}
		return true;
	}

	void index_frames(agi::ProgressSink *progress) {
		const int64_t total_ms = stream_duration_ms();
		if (progress && total_ms <= 0)
			progress->SetIndeterminate();
		if (!index_by_packets(progress, total_ms))
			index_by_decode(progress, total_ms);
		if (progress && total_ms > 0)
			progress->SetProgress(total_ms, total_ms);

		if (frame_pts.empty())
			throw VideoOpenError("ffmpeg video provider: okunabilir video karesi yok");
		if (exact_pts && frame_pts.size() > 1) {
			std::vector<int> times;
			times.reserve(frame_pts.size());
			for (auto stamp : frame_pts) {
				auto ms = av_rescale_q(stamp - frame_pts.front(),
					fmt->streams[stream_idx]->time_base, {1, 1000});
				if (ms > std::numeric_limits<int>::max() || (!times.empty() && ms <= times.back())) {
					times.clear();
					break;
				}
				times.push_back(static_cast<int>(ms));
			}
			if (!times.empty() && !matches_nominal_fps(times))
				fps = agi::vfr::Framerate(std::move(times));
		}
		rewind();
	}

	/// frame_buf'i güncel dec hattından BGRA'ya ölçekle ve önbelleğe işle
	void fill_cache(VideoFrame &frame) {
		uint8_t *dst[4] = {frame_buf.empty() ? nullptr : &frame_buf[0], nullptr, nullptr, nullptr};
		int dst_stride[4] = {width * 4, 0, 0, 0};
		sws_scale(scaler, cur_frame->data, cur_frame->linesize, 0, height, dst, dst_stride);
		frame.data.resize(frame_buf.size());
		std::copy(frame_buf.begin(), frame_buf.end(), frame.data.begin());
		frame.width = width;
		frame.height = height;
		frame.pitch = (size_t)width * 4;
		frame.flipped = false;
		buf_no = cur_frame_no;
	}

public:
	FFmpegVideoProvider(agi::fs::path const& filename, agi::BackgroundRunner *runner) {
		try { open(filename, runner); }
		catch (...) { close(); throw; }
	}
	~FFmpegVideoProvider() override { close(); }

private:
	void open(agi::fs::path const& filename, agi::BackgroundRunner *runner) {
		avformat_network_init();

		std::string path = std::filesystem::path(filename.native()).generic_u8string();
		if (avformat_open_input(&fmt, path.c_str(), nullptr, nullptr) < 0)
			throw VideoNotSupported("ffmpeg video provider: dosya açılamadı: " + path);
		if (avformat_find_stream_info(fmt, nullptr) < 0)
			throw VideoOpenError("ffmpeg video provider: akış bilgisi yok: " + path);

		const AVCodec *codec = nullptr;
		int rc = av_find_best_stream(fmt, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0);
		if (rc < 0 || !codec)
			throw VideoNotSupported("ffmpeg video provider: video akışı yok: " + path);
		stream_idx = rc;
		AVStream *st = fmt->streams[stream_idx];

		codec_ctx = avcodec_alloc_context3(codec);
		// FFmpeg'in varsayılanı tek iş parçacığıdır; 0 çekirdek sayısına göre seçer.
		// 1080p HEVC'de konuma gitmek tek çekirdekle bir saniyeyi buluyordu.
		if (codec_ctx) codec_ctx->thread_count = 0;
		if (!codec_ctx || avcodec_parameters_to_context(codec_ctx, st->codecpar) < 0 ||
		    avcodec_open2(codec_ctx, codec, nullptr) < 0)
			throw VideoOpenError("ffmpeg video provider: codec zinciri kurulamadı");

		width = codec_ctx->width;
		height = codec_ctx->height;
		if (width <= 0 || height <= 0)
			throw VideoOpenError("ffmpeg video provider: geçersiz çözünürlük");

		AVRational r_fps = av_guess_frame_rate(fmt, st, nullptr);
		if (r_fps.num <= 0 || r_fps.den <= 0)
			r_fps = st->avg_frame_rate;
		if (r_fps.num <= 0 || r_fps.den <= 0)
			throw VideoOpenError("ffmpeg video provider: kare hızı çözümlenemedi");
		fps = agi::vfr::Framerate(r_fps.num, r_fps.den);
		nominal_fps = r_fps;

		AVRational sar = st->sample_aspect_ratio;
		dar = sar.num > 0 && sar.den > 0
		          ? (double)width * sar.num / ((double)height * sar.den)
		          : (double)width / height;

		// BGRA ölçekleyici — VideoFrame verisi bgra8 düzende (video_frame.h)
		scaler = sws_getContext(width, height, codec_ctx->pix_fmt,
		                        width, height, AV_PIX_FMT_BGRA,
		                        SWS_BICUBIC, nullptr, nullptr, nullptr);
		if (!scaler)
			throw VideoOpenError("ffmpeg video provider: swscale kurulamadı");

		// swscale matrisi kendisi seçmez, söylenmezse her videoyu BT.601 sayar.
		color_space = codec_ctx->colorspace;
		const bool full_range = codec_ctx->color_range == AVCOL_RANGE_JPEG;
		ColorMatrix::guess_colorspace(color_space, color_range, width, height);
		// guess_colorspace aralığı hep sınırlı (TV) sayar; tam aralık korunur.
		color_range = full_range ? AGI_CR_JPEG : AGI_CR_MPEG;
		if (color_space != AGI_CS_RGB) {
			const int *coefficients = sws_getCoefficients(color_space);
			sws_setColorspaceDetails(scaler, coefficients, full_range,
			                         coefficients, 1, 0, 1 << 16, 1 << 16);
		}

		cur_frame = av_frame_alloc();
		if (!cur_frame) throw VideoOpenError("ffmpeg video provider: kare tamponu yok");
		frame_buf.resize((size_t)width * height * 4);
		if (runner) runner->Run([&](agi::ProgressSink *progress) { index_frames(progress); });
		else index_frames(nullptr);
	}

	void close() {
		if (cur_frame) av_frame_free(&cur_frame);
		if (scaler) sws_freeContext(scaler);
		if (codec_ctx) avcodec_free_context(&codec_ctx);
		if (fmt) avformat_close_input(&fmt);
	}

public:
	void GetFrame(int n, VideoFrame &frame) override {
		if (n < 0 || n >= GetFrameCount())
			throw VideoDecodeError("ffmpeg video provider: kare dizin dışında");
		if (buf_no == n) {
			// tek kare önbellek isabeti
			frame.data.resize(frame_buf.size());
			std::copy(frame_buf.begin(), frame_buf.end(), frame.data.begin());
			frame.width = width;
			frame.height = height;
			frame.pitch = (size_t)width * 4;
			frame.flipped = false;
			return;
		}

		bool jump = n < cur_frame_no || n - cur_frame_no > 32;
		if (jump && exact_pts) {
			auto target = frame_pts[n];
			seek_to(target);
			int64_t pts;
			while (step_decode(pts)) {
				if (pts == target) {
					cur_frame_no = n;
					fill_cache(frame);
					return;
				}
				if (pts != AV_NOPTS_VALUE && pts > target) break;
			}
			rewind();
		} else if (n < cur_frame_no) {
			rewind();
		}
		while (cur_frame_no < n) {
			int64_t pts;
			if (!step_decode(pts)) throw VideoDecodeError("ffmpeg video provider: kare okunamadı");
			++cur_frame_no;
		}

		fill_cache(frame);
	}

	void SetColorSpace(std::string const& matrix) override { (void)matrix; }

	int GetFrameCount() const override { return static_cast<int>(frame_pts.size()); }

	int GetWidth() const override { return width; }
	int GetHeight() const override { return height; }
	double GetDAR() const override { return dar; }
	agi::vfr::Framerate GetFPS() const override { return fps; }

	std::vector<int> GetKeyFrames() const override { return keyframes; }

	std::string GetColorSpace() const override {
		return ColorMatrix::colormatrix_description(color_space, color_range);
	}

	std::string GetDecoderName() const override { return "FFmpeg (velnosub)"; }

	bool HasAudio() const override {
		for (unsigned i = 0; i < fmt->nb_streams; ++i)
			if (fmt->streams[i]->codecpar->codec_type == AVMEDIA_TYPE_AUDIO)
				return true;
		return false;
	}
};
} // namespace

std::unique_ptr<VideoProvider> CreateFFmpegVideoProvider(agi::fs::path const& filename, std::string const&, agi::BackgroundRunner *runner) {
	return std::make_unique<FFmpegVideoProvider>(filename, runner);
}

#endif // WITH_VELNOSUB_FFMPEG
