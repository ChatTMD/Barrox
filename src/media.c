// Small ABI bridge compiled against the pinned FFmpeg headers. No filenames,
// external resources or process launches: every byte comes from Shell's IStream.
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <libavutil/avstring.h>
#include <libavutil/display.h>
#include <libavutil/time.h>
#include <libavutil/imgutils.h>
#include <dav1d/dav1d.h>
#include <libswscale/swscale.h>

typedef struct {
    void *opaque;
    int (*read)(void*, uint8_t*, int);
    int64_t (*seek)(void*, int64_t, int);
    int64_t deadline;
    int64_t remaining;
} Input;

static int expired(void *opaque) {
    Input *in = opaque;
    return in->remaining <= 0 || av_gettime_relative() > in->deadline;
}
static int read_bytes(void *opaque, uint8_t *buf, int n) {
    Input *in = opaque;
    if (expired(in)) return AVERROR_EXIT;
    int got = in->read(in->opaque, buf, n);
    in->remaining -= got;
    return got > 0 ? got : AVERROR_EOF;
}
static int64_t seek_bytes(void *opaque, int64_t off, int whence) {
    Input *in = opaque;
    if (expired(in)) return AVERROR_EXIT;
    return in->seek(in->opaque, off, whence & ~AVSEEK_FORCE);
}
static int deny_open(AVFormatContext *s, AVIOContext **io, const char *url,
                     int flags, AVDictionary **opts) {
    return AVERROR(EACCES);
}
static int rotation(const AVPacketSideData *data, int count) {
    const AVPacketSideData *sd = av_packet_side_data_get(data, count, AV_PKT_DATA_DISPLAYMATRIX);
    if (!sd || sd->size < 36) return 0;
    double a = av_display_rotation_get((const int32_t*)sd->data);
    if (a > 135 || a < -135) return 2;
    return a > 45 ? 3 : a < -45 ? 1 : 0;
}
static void fit(int w, int h, int limit, int *ow, int *oh) {
    int m = FFMAX(w,h);
    int n = FFMIN(m,limit);
    *ow = FFMAX(1, ((int64_t)w*n + m/2)/m);
    *oh = FFMAX(1, ((int64_t)h*n + m/2)/m);
}
// For a short HEVC seek, frame threading can decode several unneeded
// pictures before returning the requested one. Use the stream's time base
// rather than a percentage threshold (1% of a movie may be many seconds).
static int near_start(const AVStream *s, int64_t target) {
    if(target==AV_NOPTS_VALUE) return 1;
    int64_t start=s->start_time==AV_NOPTS_VALUE ? 0 : s->start_time;
    AVRational rate=s->avg_frame_rate;
    if(rate.num<=0 || rate.den<=0) rate=s->r_frame_rate;
    if(rate.num<=0 || rate.den<=0 || target<start) return 0;
    int64_t span=av_rescale_q(8,av_inv_q(rate),s->time_base);
    return span>=0 && (uint64_t)target-(uint64_t)start<=(uint64_t)span;
}
static AVCodecContext *decoder(AVStream *s, int64_t target) {
    AVCodecParameters *p = s->codecpar;
    const AVCodec *c = avcodec_find_decoder(p->codec_id);
    if (!c || c->type != AVMEDIA_TYPE_VIDEO) return NULL;
    AVCodecContext *ctx = avcodec_alloc_context3(c);
    if (!ctx) return NULL;
    int64_t pixels=(int64_t)p->width*p->height;
    // For a single small picture, starting slice workers costs more than
    // decoding it inline. Keep the seek and high-resolution paths intact.
    ctx->thread_count = target==AV_NOPTS_VALUE && pixels>0 && pixels<1280*720 ? 1 : 2;
    ctx->thread_type = FF_THREAD_SLICE;
    // Large HEIC stills and the first HEVC pictures can use parallel
    // slices without waiting for later frames.
    if(p->codec_id==AV_CODEC_ID_HEVC && pixels>=1280*720 && near_start(s,target)) {
        ctx->thread_count=4;
    } else if(target!=AV_NOPTS_VALUE && p->width>=640 && p->height>0 &&
              pixels<=4096*2160 &&
              (p->codec_id==AV_CODEC_ID_H264 || p->codec_id==AV_CODEC_ID_HEVC)) {
        ctx->thread_type=FF_THREAD_FRAME | FF_THREAD_SLICE;
        ctx->thread_count=4;
    }
    ctx->max_pixels = 100000000;
    if (avcodec_parameters_to_context(ctx,p)<0 || avcodec_open2(ctx,c,NULL)<0)
        avcodec_free_context(&ctx);
    return ctx;
}
// Scale into a padded scratch plane so SIMD writes cannot cross tile edges.
static int paint(AVFrame *f, uint8_t *dst, int pitch, int w, int h) {
    int stride[4] = { FFALIGN(4*w,64) };
    uint8_t *planes[4] = { av_malloc((size_t)stride[0]*h + 64) };
    if (!planes[0]) return 0;
    SwsContext *ctx = sws_getContext(f->width,f->height,f->format,w,h,
                                     AV_PIX_FMT_BGRA,SWS_BILINEAR,NULL,NULL,NULL);
    if (ctx && f->color_range==AVCOL_RANGE_JPEG) {
        const int *cs=sws_getCoefficients(SWS_CS_DEFAULT);
        sws_setColorspaceDetails(ctx,cs,1,cs,1,0,1<<16,1<<16);
    }
    int ok = ctx && sws_scale(ctx,(const uint8_t *const*)f->data,f->linesize,
                              0,f->height,planes,stride)==h;
    if (ok) for (int y=0;y<h;y++)
        memcpy(dst+y*pitch, planes[0]+y*stride[0], w*4);
    sws_freeContext(ctx);
    av_free(planes[0]);
    return ok;
}
// AV1 video keeps decoder references across packets. Image tiles are independent.
static int av1_frame(const AVCodecParameters *par, const AVPacket *pkt, AVFrame *frame, Dav1dContext **video, Dav1dPicture *held) {
    static const enum AVPixelFormat formats[3][4]={
        {AV_PIX_FMT_GRAY8,AV_PIX_FMT_YUV420P,AV_PIX_FMT_YUV422P,AV_PIX_FMT_YUV444P},
        {AV_PIX_FMT_GRAY10LE,AV_PIX_FMT_YUV420P10LE,AV_PIX_FMT_YUV422P10LE,AV_PIX_FMT_YUV444P10LE},
        {AV_PIX_FMT_GRAY12LE,AV_PIX_FMT_YUV420P12LE,AV_PIX_FMT_YUV422P12LE,AV_PIX_FMT_YUV444P12LE}
    };
    if(!pkt || pkt->size<=0 || pkt->size>64*1024*1024) return 0;
    Dav1dSettings opts;
    dav1d_default_settings(&opts);
    int64_t pixels=(int64_t)par->width*par->height;
    opts.n_threads=pixels>0 && pixels<1280*720 ? 1 : 2;
    opts.max_frame_delay=1;
    opts.frame_size_limit=100000000;
    Dav1dContext *ctx=video ? *video : NULL;
    Dav1dPicture pic={0};
    Dav1dData input={0};
    int first=!ctx;
    if(first && dav1d_open(&ctx,&opts)<0) return 0;
    if(video) *video=ctx;
    int ok=0;
    // Skip the four-byte av1C record and prepend any configuration OBUs.
    int prefix=first && par->extradata_size>4 && par->extradata_size<1048576 &&
        par->extradata[0]==0x81 ? par->extradata_size-4 : 0;
    uint8_t *buf=dav1d_data_create(&input,prefix+pkt->size);
    if(!buf) goto end;
    if(prefix) memcpy(buf,par->extradata+4,prefix);
    memcpy(buf+prefix,pkt->data,pkt->size);
    input.m.timestamp=pkt->pts;
    if(dav1d_send_data(ctx,&input)<0 || dav1d_get_picture(ctx,&pic)<0) goto end;
    if(pic.p.bpc<8 || pic.p.bpc>12 || (unsigned)pic.p.layout>3) goto end;
    frame->best_effort_timestamp=pic.m.timestamp;
    frame->width=pic.p.w;
    frame->height=pic.p.h;
    frame->format=formats[(pic.p.bpc-8)/2][pic.p.layout];
    frame->color_range=pic.seq_hdr->color_range?AVCOL_RANGE_JPEG:AVCOL_RANGE_MPEG;
    frame->sample_aspect_ratio=par->sample_aspect_ratio;
    if(held) {
        // Borrow dav1d planes until this candidate is replaced or painted.
        // AVFrame owns no AVBufferRef for these planes.
        *held=pic;
        for(int i=0;i<3;i++) {
            frame->data[i]=pic.data[i];
            frame->linesize[i]=(int)pic.stride[i!=0];
        }
        dav1d_data_unref(&input);
        return 1;
    }
    if(av_frame_get_buffer(frame,32)<0) goto end;
    const uint8_t *src[4]={pic.data[0],pic.data[1],pic.data[2],NULL};
    int lines[4]={(int)pic.stride[0],(int)pic.stride[1],(int)pic.stride[1],0};
    av_image_copy(frame->data,frame->linesize,src,lines,frame->format,frame->width,frame->height);
    ok=1;
end:
    dav1d_picture_unref(&pic);
    dav1d_data_unref(&input);
    if(!video) dav1d_close(&ctx);
    return ok;
}
// HEIF/AVIF grids store the primary image as many independently coded tiles.
static int grid(AVFormatContext *fmt, AVStreamGroup *g, int limit, uint8_t *out,
                int *dims, AVPacket *pkt, AVFrame *frame) {
    AVStreamGroupTileGrid *t = g->params.tile_grid;
    if (!t || !t->nb_tiles || t->nb_tiles>512 || t->width<=0 || t->height<=0 ||
        t->width>65536 || t->height>65536 || t->horizontal_offset || t->vertical_offset) return 0;
    fit(t->width,t->height,limit,dims,dims+1);
    dims[2]=rotation(t->coded_side_data,t->nb_coded_side_data);
    uint8_t done[512]={0};
    unsigned left=t->nb_tiles;
    for (int n=0;n<1024 && left && av_read_frame(fmt,pkt)>=0;n++,av_packet_unref(pkt)) {
        for (unsigned i=0;i<t->nb_tiles;i++) {
            unsigned idx=t->offsets[i].idx;
            if (done[i] || idx>=g->nb_streams || g->streams[idx]->index!=pkt->stream_index) continue;
            AVStream *tile=g->streams[idx];
            int ok;
            if(tile->codecpar->codec_id==AV_CODEC_ID_AV1) {
                ok=av1_frame(tile->codecpar,pkt,frame,NULL,NULL);
            } else {
                AVCodecContext *c=decoder(tile,AV_NOPTS_VALUE);
                if (!c) return 0;
                ok=avcodec_send_packet(c,pkt)>=0;
                if(ok) {
                    avcodec_send_packet(c,NULL);
                    ok=avcodec_receive_frame(c,frame)>=0;
                }
                avcodec_free_context(&c);
            }
            if(!ok) return 0;
            int x=t->offsets[i].horizontal, y=t->offsets[i].vertical;
            if(x<0 || y<0 || x>=t->width || y>=t->height) return 0;
            int w=FFMIN(t->width-x,frame->width),h=FFMIN(t->height-y,frame->height);
            int x0=x*dims[0]/t->width, y0=y*dims[1]/t->height;
            int dw=(x+w)*dims[0]/t->width-x0, dh=(y+h)*dims[1]/t->height-y0;
            frame->width=w;
            frame->height=h;
            if(dw>0 && dh>0 && !paint(frame,out+4*(y0*dims[0]+x0),4*dims[0],dw,dh)) return 0;
            av_frame_unref(frame);
            done[i]=1;
            left--;
        }
    }
    return !left;
}

// TGA has no identifying prefix and PAM auto-probing can miss P7 headers.
// These are single-image codecs, so submit one bounded packet directly.
static enum AVCodecID standalone(AVIOContext *io) {
    uint8_t h[18];
    int n = avio_read(io, h, sizeof h);
    avio_seek(io, 0, SEEK_SET);
    if (n != sizeof h) return AV_CODEC_ID_NONE;
    if (h[0]=='P' && h[1]=='7' && (h[2]=='\n' || h[2]=='\r')) return AV_CODEC_ID_PAM;
    int kind = h[2] & ~8;
    if (h[1] > 1 || kind < 1 || kind > 3 || (kind==1) != (h[1]==1) ||
        !(h[12]|h[13]) || !(h[14]|h[15])) return AV_CODEC_ID_NONE;
    switch (h[16]) {
        case 8: case 15: case 16: case 24: case 32: return AV_CODEC_ID_TARGA;
        default: return AV_CODEC_ID_NONE;
    }
}


// Convert the fraction to stream ticks, including a non-zero presentation origin.
// Seek to an earlier sync sample and decode forward to the frame on screen.
static int64_t seek_percent(AVFormatContext *fmt, AVStream *s, int percent) {
    if(percent<=0 || percent>100 || s->nb_frames==1 ||
       (s->disposition & (AV_DISPOSITION_ATTACHED_PIC | AV_DISPOSITION_STILL_IMAGE)) ||
       s->time_base.num<=0 || s->time_base.den<=0) return AV_NOPTS_VALUE;
    int64_t duration=s->duration;
    if(duration<=0 && fmt->duration>0)
        duration=av_rescale_q(fmt->duration,AV_TIME_BASE_Q,s->time_base);
    if(duration<=0) return AV_NOPTS_VALUE;
    int64_t start=s->start_time==AV_NOPTS_VALUE ? 0 : s->start_time;
    if(start>INT64_MAX-duration) return AV_NOPTS_VALUE;
    int64_t offset=av_rescale(duration,percent,100);
    int64_t target=start+FFMIN(offset,duration-1);
    // Transport/program streams can seek to a dependent packet. Leave room
    // for the decoder to reach a sync sample before the requested time.
    int64_t seek_to=target;
    if(av_match_name(fmt->iformat->name,"mpegts,mpeg")) {
        int64_t preroll=av_rescale_q(5,(AVRational){1,1},s->time_base);
        if(offset<=preroll) return target;
        seek_to-=preroll;
    }
    if(av_seek_frame(fmt,s->index,seek_to,AVSEEK_FLAG_BACKWARD)<0) {
        av_seek_frame(fmt,s->index,start,AVSEEK_FLAG_BACKWARD);
        return AV_NOPTS_VALUE;
    }
    return target;
}

// H.264/HEVC can hold the first picture for reordering. Only drain early
// for an AVC/HEVC configuration record and a sync sample at timeline zero.
static int independent_start(const AVStream *s, const AVPacket *pkt) {
    const AVCodecParameters *p=s->codecpar;
    return pkt->pts==0 && (s->start_time==0 || s->start_time==AV_NOPTS_VALUE) &&
        (pkt->flags & (AV_PKT_FLAG_KEY|AV_PKT_FLAG_CORRUPT|AV_PKT_FLAG_DISCARD))==AV_PKT_FLAG_KEY &&
        (p->codec_id==AV_CODEC_ID_H264 || p->codec_id==AV_CODEC_ID_HEVC) &&
        p->extradata && p->extradata_size>0 && p->extradata[0]==1;
}

__declspec(dllexport) int render_at(void *opaque, int (*read)(void*,uint8_t*,int),
        int64_t (*seek)(void*,int64_t,int), int limit, uint8_t *out, int *dims, int percent) {
    Input in={opaque,read,seek,av_gettime_relative()+4000000,64*1024*1024};
    int ok=0;
    AVFormatContext *fmt=avformat_alloc_context();
    AVCodecContext *ctx=NULL;
    AVFrame *frame=av_frame_alloc(), *chosen=av_frame_alloc();
    Dav1dContext *video=NULL;
    Dav1dPicture candidate={0},selected={0};
    AVPacket *pkt=av_packet_alloc();
    AVIOContext *io=NULL;
    uint8_t *buf=av_malloc(65536);
    if(!fmt || !frame || !chosen || !pkt || !buf) goto end;
    io=avio_alloc_context(buf,65536,0,&in,read_bytes,NULL,seek_bytes);
    if(!io) goto end;
    fmt->pb=io;
    fmt->flags|=AVFMT_FLAG_CUSTOM_IO;
    fmt->io_open=deny_open;
    fmt->interrupt_callback=(AVIOInterruptCB){expired,&in};
    fmt->probesize=2097152;
    fmt->max_analyze_duration=500000;
    fmt->max_streams=1024;
    enum AVCodecID still = standalone(io);
    if (still != AV_CODEC_ID_NONE) {
        int64_t len=avio_size(io);
        const AVCodec *codec=avcodec_find_decoder(still);
        if (!codec || len<=0 || len>64*1024*1024) goto end;
        ctx=avcodec_alloc_context3(codec);
        if (!ctx) goto end;
        ctx->max_pixels=100000000;
        ctx->thread_count=1;
        if (avcodec_open2(ctx,codec,NULL)<0 || av_get_packet(io,pkt,(int)len)!=len ||
            avcodec_send_packet(ctx,pkt)<0 || avcodec_receive_frame(ctx,frame)<0) goto end;
        fit(frame->width,frame->height,limit,dims,dims+1);
        ok=paint(frame,out,dims[0]*4,dims[0],dims[1]);
        goto end;
    }
    const AVInputFormat *type=NULL;
    if(av_probe_input_buffer2(io,&type,"",NULL,0,524288)<0 || !type ||
       (type->flags & AVFMT_NOFILE) ||
       av_match_name(type->name,"concat,hls,dash,avisynth,vapoursynth,webm_dash_manifest,sdp,rtsp,tty")) goto end;
    if(avformat_open_input(&fmt,NULL,type,NULL)<0) goto end;
    if(av_match_name(type->name,"gif,apng,webp,image2,image2pipe") || strstr(type->name,"_pipe"))
        percent=0;
    for(unsigned i=0;i<fmt->nb_stream_groups;i++) {
        AVStreamGroup *g=fmt->stream_groups[i];
        if(g->type==AV_STREAM_GROUP_PARAMS_TILE_GRID) {
            ok=grid(fmt,g,limit,out,dims,pkt,frame);
            goto end;
        }
    }
    int idx=av_find_best_stream(fmt,AVMEDIA_TYPE_VIDEO,-1,-1,NULL,0);
    if(idx<0 || !fmt->streams[idx]->codecpar->width ||
       (percent>0 && fmt->streams[idx]->duration<=0 && fmt->duration<=0)) {
        avformat_find_stream_info(fmt,NULL);
        idx=av_find_best_stream(fmt,AVMEDIA_TYPE_VIDEO,-1,-1,NULL,0);
    }
    if(idx<0) goto end;
    AVStream *s=fmt->streams[idx];
    int64_t target=seek_percent(fmt,s,percent);
    int av1=s->codecpar->codec_id==AV_CODEC_ID_AV1;
    if(!av1 && !(ctx=decoder(s,target))) goto end;
    int done=0,first_packet=1;
    for(int n=0;n<2048 && !done && !expired(&in);n++) {
        int eof=av_read_frame(fmt,pkt)<0;
        if(eof || pkt->stream_index==idx) {
            if(first_packet && !eof && percent==0 && independent_start(s,pkt)) {
                if(avcodec_send_packet(ctx,pkt)>=0) {
                    avcodec_send_packet(ctx,NULL);
                    if(avcodec_receive_frame(ctx,chosen)>=0 && chosen->best_effort_timestamp==0 &&
                       !chosen->decode_error_flags && !(chosen->flags & AV_FRAME_FLAG_CORRUPT))
                        break;
                }
                // A split sample or field may need more input. Replay the
                // untouched packet through a fresh decoder in the normal loop.
                av_frame_unref(chosen);
                avcodec_free_context(&ctx);
                if(!(ctx=decoder(s,AV_NOPTS_VALUE))) goto end;
            }
            first_packet=0;
            int sent=av1 || avcodec_send_packet(ctx,eof?NULL:pkt)>=0;
            while(sent && !expired(&in)) {
                av_frame_unref(frame);
                if(av1) {
                    if(eof || !av1_frame(s->codecpar,pkt,frame,&video,&candidate)) break;
                } else if(avcodec_receive_frame(ctx,frame)<0) break;
                int64_t pts=frame->best_effort_timestamp;
                if(target!=AV_NOPTS_VALUE && pts>target && chosen->width) {
                    done=1;
                    break;
                }
                if(av1) {
                    dav1d_picture_unref(&selected);
                    selected=candidate;
                    candidate=(Dav1dPicture){0};
                }
                AVFrame *tmp=chosen;
                chosen=frame;
                frame=tmp;
                if(target==AV_NOPTS_VALUE || pts==AV_NOPTS_VALUE || pts>=target) {
                    done=1;
                    break;
                }
                if(av1) break;
            }
        }
        av_packet_unref(pkt);
        if(eof) break;
    }
    if(chosen->width>0 && chosen->height>0) {
        int w=chosen->width,h=chosen->height;
        AVRational sar=chosen->sample_aspect_ratio;
        if(sar.num>0 && sar.den>0) {
            int64_t display=av_rescale(w,sar.num,sar.den);
            if(display>0 && display<=100000) w=(int)display;
        }
        fit(w,h,limit,dims,dims+1);
        dims[2]=rotation(s->codecpar->coded_side_data,s->codecpar->nb_coded_side_data);
        ok=paint(chosen,out,dims[0]*4,dims[0],dims[1]);
    }
end:
    dav1d_picture_unref(&candidate);
    dav1d_picture_unref(&selected);
    if(video) dav1d_close(&video);
    av_frame_free(&chosen);
    avcodec_free_context(&ctx);
    av_frame_free(&frame);
    av_packet_free(&pkt);
    avformat_close_input(&fmt);
    if(io) av_freep(&io->buffer); else av_free(buf);
    avio_context_free(&io);
    return ok;
}

// A shell host may still have the previous provider loaded during an update.
__declspec(dllexport) int render(void *opaque, int (*read)(void*,uint8_t*,int),
        int64_t (*seek)(void*,int64_t,int), int limit, uint8_t *out, int *dims) {
    return render_at(opaque,read,seek,limit,out,dims,0);
}
