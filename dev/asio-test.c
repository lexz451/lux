/* Plays the part of a Windows music program: opens WineASIO as AmpliTube does,
 * runs for a while and says what it got and whether the sound kept up. It plays
 * silence, or a very quiet tone. See dev/README.md.
 *
 *   asio-test.exe [seconds] [load in % of each cycle] [tone | loop]
 *
 * ASIO_DRIVER picks another driver by its name in the registry. A buffer or rate that
 * changes meanwhile makes it close the driver and open it again, as AmpliTube does.
 *
 * "tone" plays 440 Hz at -60 dB. "loop" measures the round trip, with a cable from the
 * first output to the first input: five quiet clicks a second, and how many samples later
 * each comes back. Nothing of what comes in is ever played.
 */
#include <windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

/* The parts of the ASIO interface used here, by their published layout. */
typedef struct { LONG input, channel; void *buffers[2]; } BufferInfo;
typedef struct { LONG channel, input, active, group, type; char name[32]; } ChannelInfo;
typedef struct {
    void (*buffer_switch)(LONG index, LONG direct);
    void (*rate_changed)(double rate);
    LONG (*message)(LONG selector, LONG value, void *message, double *opt);
    void *(*buffer_switch_time)(void *params, LONG index, LONG direct);
} Callbacks;

typedef struct Asio Asio;
typedef struct {
    HRESULT (*QueryInterface)(Asio *, REFIID, void **);
    ULONG (*AddRef)(Asio *);
    ULONG (*Release)(Asio *);
    LONG (*init)(Asio *, void *window);
    void (*name)(Asio *, char *);
    LONG (*version)(Asio *);
    void (*error)(Asio *, char *);
    LONG (*start)(Asio *);
    LONG (*stop)(Asio *);
    LONG (*channels)(Asio *, LONG *in, LONG *out);
    LONG (*latencies)(Asio *, LONG *in, LONG *out);
    LONG (*buffer_size)(Asio *, LONG *min, LONG *max, LONG *preferred, LONG *step);
    LONG (*can_rate)(Asio *, double);
    LONG (*rate)(Asio *, double *);
    LONG (*set_rate)(Asio *, double);
    LONG (*clocks)(Asio *, void *, LONG *);
    LONG (*set_clock)(Asio *, LONG);
    LONG (*position)(Asio *, void *, void *);
    LONG (*channel_info)(Asio *, ChannelInfo *);
    LONG (*create_buffers)(Asio *, BufferInfo *, LONG count, LONG size, Callbacks *);
    LONG (*dispose_buffers)(Asio *);
    LONG (*control_panel)(Asio *);
    LONG (*future)(Asio *, LONG, void *);
    LONG (*output_ready)(Asio *);
} AsioVtbl;
struct Asio { const AsioVtbl *v; };

#define FLOAT32 19
#define CHANNELS 4 /* two in, two out */

static BufferInfo buffers[CHANNELS];
static LONG size;
static double rate, load, phase;
static int tone, loop;
static LONG position, clicks, delays[1000];
static float loudest, faintest = 1, quiet;
static LONG found;
static LARGE_INTEGER frequency, last;
static double longest;
static float peak[2];
static LONG cycles, late, resets;
static volatile LONG start_over;

static double since(LARGE_INTEGER t)
{
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    return (double)(now.QuadPart - t.QuadPart) / frequency.QuadPart;
}

/* Five clicks a second. The loudest sample until the next one is the click coming back. */
static void click(const float *in, float *out)
{
    LONG every = (LONG)rate / 5;
    for (LONG i = 0; i < size; i++) {
        if (position == every) {
            if (clicks && loudest < faintest)
                faintest = loudest;
            if (clicks < 1000)
                delays[clicks++] = found;
            position = 0;
            loudest = 0;
        }
        if (fabsf(in[i]) > loudest) {
            loudest = fabsf(in[i]);
            found = position;
        }
        /* The last tenth of the time has only noise in it. */
        if (position > every * 9 / 10 && fabsf(in[i]) > quiet)
            quiet = fabsf(in[i]);
        if (!position)
            out[i] = 0.1f;
        position++;
    }
}

static int by_size(const void *a, const void *b)
{
    return *(const LONG *)a - *(const LONG *)b;
}

static void buffer_switch(LONG index, LONG direct)
{
    double cycle = size / rate;
    LARGE_INTEGER now;
    QueryPerformanceCounter(&now);
    if (last.QuadPart) {
        double gap = (double)(now.QuadPart - last.QuadPart) / frequency.QuadPart;
        if (gap > longest)
            longest = gap;
        if (gap > 2 * cycle)
            late++;
    }
    last = now;
    for (int c = 0; c < 2; c++) {
        const float *in = buffers[c].buffers[index];
        for (LONG i = 0; i < size; i++)
            if (fabsf(in[i]) > peak[c])
                peak[c] = fabsf(in[i]);
    }
    for (LONG i = 0; i < size; i++) {
        float s = tone ? (float)(0.001 * sin(phase)) : 0;
        phase += 2 * 3.14159265358979 * 440 / rate;
        ((float *)buffers[2].buffers[index])[i] = s;
        ((float *)buffers[3].buffers[index])[i] = s;
    }
    if (loop)
        click(buffers[0].buffers[index], buffers[2].buffers[index]);
    while (since(now) < cycle * load)
        ;
    cycles++;
}

static void rate_changed(double r)
{
    printf("rate changed to %.0f\n", r);
    fflush(stdout);
}

static LONG message(LONG selector, LONG value, void *msg, double *opt)
{
    if (selector == 1) /* which ones are answered */
        return value >= 2 && value <= 6;
    if (selector == 2) /* version of the interface */
        return 2;
    printf("message %ld value %ld\n", selector, value);
    fflush(stdout);
    if (selector == 3 || selector == 4)
        start_over = 1;
    return 1;
}

static void *buffer_switch_time(void *params, LONG index, LONG direct)
{
    buffer_switch(index, direct);
    return params;
}

int main(int argc, char **argv)
{
    int seconds = argc > 1 ? atoi(argv[1]) : 10;
    WCHAR text[64], key[128], driver[64] = L"WineASIO";
    DWORD bytes = sizeof text;
    CLSID id;
    Asio *asio;
    LONG in, out, min, max, step, r;
    char name[128] = "";
    Callbacks callbacks = { buffer_switch, rate_changed, message, buffer_switch_time };

    setvbuf(stdout, NULL, _IONBF, 0);
    load = (argc > 2 ? atoi(argv[2]) : 0) / 100.0;
    tone = argc > 3 && !strcmp(argv[3], "tone");
    loop = argc > 3 && !strcmp(argv[3], "loop");
    QueryPerformanceFrequency(&frequency);
    CoInitializeEx(NULL, COINIT_APARTMENTTHREADED);
    GetEnvironmentVariableW(L"ASIO_DRIVER", driver, 64);
    swprintf(key, 128, L"Software\\ASIO\\%ls", driver);
    if (RegGetValueW(HKEY_LOCAL_MACHINE, key, L"CLSID", RRF_RT_REG_SZ, NULL, text, &bytes)
        || CLSIDFromString(text, &id)) {
        puts("the driver isn't registered in this prefix");
        return 1;
    }
    r = CoCreateInstance(&id, NULL, CLSCTX_INPROC_SERVER, &id, (void **)&asio);
    if (r) {
        printf("the driver didn't load: %08lx\n", r);
        return 1;
    }
    if (!asio->v->init(asio, GetDesktopWindow())) {
        asio->v->error(asio, name);
        printf("the driver didn't start: %s\n", name);
        return 1;
    }
    asio->v->name(asio, name);
    asio->v->channels(asio, &in, &out);
    asio->v->buffer_size(asio, &min, &max, &size, &step);
    asio->v->rate(asio, &rate);
    printf("%s: %ld in, %ld out, %.0f Hz, buffer %ld (%ld to %ld)\n", name, in, out, rate, size, min, max);
    for (LONG c = 0; c < CHANNELS; c++) {
        ChannelInfo info = { .channel = c % 2, .input = c < 2 };
        asio->v->channel_info(asio, &info);
        printf("  %s %ld: %s, type %ld\n", c < 2 ? "in" : "out", c % 2, info.name, info.type);
        if (info.type != FLOAT32) {
            puts("not 32-bit float, which this test expects");
            return 1;
        }
        buffers[c].input = c < 2;
        buffers[c].channel = c % 2;
    }
    r = asio->v->create_buffers(asio, buffers, CHANNELS, size, &callbacks);
    if (r) {
        printf("no buffers: %ld\n", r);
        return 1;
    }
    asio->v->latencies(asio, &in, &out);
    printf("latency it reports: %ld in, %ld out\n", in, out);
    r = asio->v->start(asio);
    printf("start: %ld\n", r);
    fflush(stdout);
    for (int i = 0; i < seconds * 10; i++) {
        MSG m;
        while (PeekMessageW(&m, NULL, 0, 0, PM_REMOVE))
            DispatchMessageW(&m);
        Sleep(100);
        if (start_over) {
            start_over = 0;
            resets++;
            asio->v->stop(asio);
            asio->v->dispose_buffers(asio);
            asio->v->Release(asio);
            r = CoCreateInstance(&id, NULL, CLSCTX_INPROC_SERVER, &id, (void **)&asio);
            if (r || !asio->v->init(asio, GetDesktopWindow())) {
                printf("the driver didn't open again: %08lx\n", r);
                return 1;
            }
            asio->v->buffer_size(asio, &min, &max, &size, &step);
            asio->v->rate(asio, &rate);
            last.QuadPart = 0;
            r = asio->v->create_buffers(asio, buffers, CHANNELS, size, &callbacks);
            printf("started over: buffer %ld, %.0f Hz, %ld %ld\n", size, rate, r, asio->v->start(asio));
        }
    }
    asio->v->stop(asio);
    asio->v->latencies(asio, &in, &out);
    printf("cycles %ld in %d s, %.0f expected; longest gap %.2f ms, a cycle is %.2f ms; %ld gaps over two cycles\n",
        cycles, seconds, seconds * rate / size, longest * 1000, size / rate * 1000, late);
    printf("latency at the end: %ld in, %ld out; loudest input %.1f and %.1f dB; %ld requests to start over\n", in, out,
        20 * log10(peak[0] + 1e-9), 20 * log10(peak[1] + 1e-9), resets);
    if (loop && clicks > 1) {
        /* The first one went out while the driver was starting. */
        qsort(delays + 1, clicks - 1, sizeof *delays, by_size);
        LONG middle = delays[1 + (clicks - 1) / 2];
        printf("round trip: %ld samples, %.2f ms; %ld clicks, %ld to %ld; the faintest %.1f dB, noise %.1f dB\n",
            middle, middle / rate * 1000, clicks - 1, delays[1], delays[clicks - 1],
            20 * log10(faintest + 1e-9), 20 * log10(quiet + 1e-9));
    }
    asio->v->dispose_buffers(asio);
    asio->v->Release(asio);
    return 0;
}
