/* Android (EXPERIMENTAL): Resistance 2 runtime environment, logging, ADPF
 * performance hints, and thermal telemetry inside the APK.
 *
 * Adapted from the Resistance 1 and PES 2013 Android ports, tailored for
 * Resistance 2's single-ELF layout (BCUS98120) and Adreno/Mali mobile GPUs.
 *
 * Everything lives in the app's internal storage (filesDir), where reads avoid
 * the shared-storage FUSE layer:
 *
 *   <root>/disc/PS3_GAME/...        the disc (android/push_data.sh)
 *   <root>/elf/EBOOT.elf            the decrypted EBOOT (libmain.so runs it)
 *   <root>/env.txt                  optional: VAR=value per line, overrides defaults
 *
 * and the app creates:
 *
 *   <root>/dev_hdd0, dev_hdd1       saves, the game's install, cache
 *   <root>/cache/{spirv,pipeguard}  Vulkan SPIR-V and pipeline caches
 *   <root>/log/boot-last.log        stdout/stderr (also logcat, tag Resistance2)
 */
#ifdef __ANDROID__

#include <SDL2/SDL.h>
#include <android/log.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <sched.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <string>

static std::string s_root;
static FILE* s_logf = nullptr;
static int s_log_pipe[2] = { -1, -1 };

static void* log_pump(void*)
{
    char buf[4096];
    std::string line;
    for (;;) {
        const ssize_t n = read(s_log_pipe[0], buf, sizeof buf);
        if (n <= 0) {
            if (n < 0 && errno == EINTR) continue;
            break;
        }
        if (s_logf) { fwrite(buf, 1, (size_t)n, s_logf); fflush(s_logf); }
        for (ssize_t i = 0; i < n; i++) {
            if (buf[i] == '\n') {
                __android_log_write(ANDROID_LOG_INFO, "Resistance2", line.c_str());
                line.clear();
            } else if (line.size() < 2000) {
                line.push_back(buf[i]);
            }
        }
    }
    return nullptr;
}

static void log_start(void)
{
    const std::string dir = s_root + "/log";
    mkdir(dir.c_str(), 0755);
    const std::string last = dir + "/boot-last.log";
    rename(last.c_str(), (dir + "/boot-prev.log").c_str());
    s_logf = fopen(last.c_str(), "w");
    if (pipe(s_log_pipe) != 0) return;
    setvbuf(stdout, nullptr, _IOLBF, 0);
    setvbuf(stderr, nullptr, _IONBF, 0);
    dup2(s_log_pipe[1], STDOUT_FILENO);
    dup2(s_log_pipe[1], STDERR_FILENO);
    pthread_t th;
    pthread_create(&th, nullptr, log_pump, nullptr);
    pthread_detach(th);
}

static void mkdirs(const std::string& path)
{
    std::string cur;
    size_t i = 0;
    while (i <= path.size()) {
        const size_t j = path.find('/', i);
        cur = path.substr(0, j == std::string::npos ? path.size() : j);
        if (!cur.empty()) mkdir(cur.c_str(), 0755);
        if (j == std::string::npos) break;
        i = j + 1;
    }
}

static bool exists(const std::string& p)
{
    struct stat st;
    return stat(p.c_str(), &st) == 0;
}

static void set_default(const char* name, const std::string& value)
{
    setenv(name, value.c_str(), 0);
}

/* <root>/env.txt: VAR=value per line, # comments; overrides the defaults. */
static void read_env_file(void)
{
    FILE* f = fopen((s_root + "/env.txt").c_str(), "r");
    if (!f) return;
    char line[2048];
    while (fgets(line, sizeof line, f)) {
        char* p = line;
        while (*p == ' ' || *p == '\t') p++;
        if (*p == '#' || *p == '\n' || !*p) continue;
        char* eq = strchr(p, '=');
        if (!eq) continue;
        *eq = 0;
        char* v = eq + 1;
        size_t len = strlen(v);
        while (len && (v[len - 1] == '\n' || v[len - 1] == '\r')) v[--len] = 0;
        setenv(p, v, 1);
        printf("[android] env.txt: %s=%s\n", p, v);
    }
    fclose(f);
}

/* ---------------------------------------------------------------------------
 * Android Dynamic Performance Framework (ADPF): PerformanceHint + Thermal
 *
 * Loaded dynamically from libandroid.so so minSdk 31 builds stay portable
 * while Android 13+ (API 33/34+) devices get real CPU governor / prime-core
 * hints for Resistance 2's RSX clock, PPU main, and SPURS worker threads.
 * PS3_ANDROID_ADPF=0 disables performance hints for A/B testing.
 * -----------------------------------------------------------------------*/
namespace {

struct APerfMgr;
struct APerfSess;
struct AThermMgr;

using fn_get_mgr     = APerfMgr* (*)(void);
using fn_create_sess = APerfSess* (*)(APerfMgr*, const int32_t*, size_t, int64_t);
using fn_get_rate    = int64_t (*)(APerfMgr*);
using fn_report_dur  = int (*)(APerfSess*, int64_t);
using fn_set_threads = int (*)(APerfSess*, const int32_t*, size_t);
using fn_close_sess  = void (*)(APerfSess*);
using fn_therm_acq   = AThermMgr* (*)(void);
using fn_therm_stat  = int (*)(AThermMgr*);
using fn_therm_head  = float (*)(AThermMgr*, int);

pthread_mutex_t s_adpf_mu = PTHREAD_MUTEX_INITIALIZER;
bool            s_adpf_inited = false;
bool            s_adpf_enabled = true;
APerfMgr*       s_perf_mgr = nullptr;
APerfSess*      s_perf_sess = nullptr;
fn_create_sess  s_fn_create = nullptr;
fn_get_rate     s_fn_rate = nullptr;
fn_report_dur   s_fn_report = nullptr;
fn_set_threads  s_fn_set_threads = nullptr;
fn_close_sess   s_fn_close = nullptr;
AThermMgr*      s_therm_mgr = nullptr;
fn_therm_stat   s_fn_therm_stat = nullptr;
fn_therm_head   s_fn_therm_head = nullptr;

int64_t         s_target_ns = 33333333ll;  /* 30 fps default; 16.67 ms when RES_UNLOCK_FPS=1 */
int64_t         s_pref_rate_ns = 0;
int64_t         s_last_report_ns = 0;
int64_t         s_pending_max_ns = 0;
int32_t         s_tids[16];
size_t          s_ntids = 0;

int64_t mono_ns(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (int64_t)ts.tv_sec * 1000000000ll + (int64_t)ts.tv_nsec;
}

/* ---------------------------------------------------------------------------
 * Qualcomm Adreno Turbo Mode (/dev/kgsl-3d0 KGSL_PROP_PWRCTRL)
 *
 * Disables aggressive GPU idle/clock down-scaling while the game is in the
 * foreground (same kernel ioctl as libadrenotools / dod3-recomp). Always
 * released on backgrounding and process exit so the GPU idles normally when
 * the user leaves the app. PS3_ADRENO_TURBO=0 disables it.
 * -----------------------------------------------------------------------*/
struct r2_kgsl_prop {
    unsigned int type;
    void*        value;
    size_t       sizebytes;
};
constexpr unsigned int kKgslPropPwrCtrl = 0xEu;
#define R2_IOCTL_KGSL_SETPROPERTY _IOW(0x09, 0x32, struct r2_kgsl_prop)

bool s_turbo_wanted = true;
bool s_turbo_active = false;
bool s_turbo_logged = false;

void adreno_apply_turbo(bool on)
{
    if (!s_turbo_wanted && on) return;
    int fd = open("/dev/kgsl-3d0", O_RDWR);
    if (fd < 0) {
        if (!s_turbo_logged) {
            s_turbo_logged = true;
            printf("[adreno] turbo unavailable (open /dev/kgsl-3d0: %s)\n", strerror(errno));
        }
        return;
    }
    uint32_t pwrctrl = on ? 0u : 1u;   /* 0 = turbo (disable pwrctrl downclock), 1 = normal */
    struct r2_kgsl_prop prop = { kKgslPropPwrCtrl, &pwrctrl, sizeof(pwrctrl) };
    int rc = ioctl(fd, R2_IOCTL_KGSL_SETPROPERTY, &prop);
    int err = errno;
    close(fd);
    if (rc == 0) {
        s_turbo_active = on;
        if (!s_turbo_logged || !on) {
            s_turbo_logged = true;
            printf("[adreno] turbo mode %s (/dev/kgsl-3d0)\n", on ? "ON" : "OFF");
        }
    } else if (!s_turbo_logged) {
        s_turbo_logged = true;
        printf("[adreno] turbo ioctl failed (%s)\n", strerror(err));
    }
}

void adreno_atexit_off(void)
{
    if (s_turbo_active) adreno_apply_turbo(false);
}

int SDLCALL android_lifecycle_watch(void*, SDL_Event* ev)
{
    if (!ev) return 1;
    switch (ev->type) {
    case SDL_APP_WILLENTERBACKGROUND:
    case SDL_APP_DIDENTERBACKGROUND:
    case SDL_APP_TERMINATING:
        if (s_turbo_active) adreno_apply_turbo(false);
        break;
    case SDL_APP_DIDENTERFOREGROUND:
        if (s_turbo_wanted) adreno_apply_turbo(true);
        break;
    default:
        break;
    }
    return 1;
}

void adpf_init_locked(void)
{
    if (s_adpf_inited) return;
    s_adpf_inited = true;

    const char* e = getenv("PS3_ANDROID_ADPF");
    if (e && e[0] == '0') {
        s_adpf_enabled = false;
        printf("[adpf] disabled by PS3_ANDROID_ADPF=0\n");
    }
    const char* unlock = getenv("RES_UNLOCK_FPS");
    if (unlock && *unlock && strcmp(unlock, "0") != 0)
        s_target_ns = 16666667ll;
    if (const char* tms = getenv("PS3_ADPF_TARGET_MS"); tms && atof(tms) >= 4.0)
        s_target_ns = (int64_t)(atof(tms) * 1e6);

    void* lib = dlopen("libandroid.so", RTLD_NOW | RTLD_NOLOAD);
    if (!lib) lib = dlopen("libandroid.so", RTLD_NOW);
    if (!lib) return;

    auto get_mgr = (fn_get_mgr)dlsym(lib, "APerformanceHint_getManager");
    s_fn_create      = (fn_create_sess)dlsym(lib, "APerformanceHint_createSession");
    s_fn_rate        = (fn_get_rate)dlsym(lib, "APerformanceHint_getPreferredUpdateRateNanos");
    s_fn_report      = (fn_report_dur)dlsym(lib, "APerformanceHint_reportActualWorkDuration");
    s_fn_set_threads = (fn_set_threads)dlsym(lib, "APerformanceHint_setThreads");
    s_fn_close       = (fn_close_sess)dlsym(lib, "APerformanceHint_closeSession");

    if (s_adpf_enabled && get_mgr && s_fn_create && s_fn_report) {
        s_perf_mgr = get_mgr();
        if (s_perf_mgr && s_fn_rate)
            s_pref_rate_ns = s_fn_rate(s_perf_mgr);
        printf("[adpf] PerformanceHint %s (target=%.2f ms, setThreads=%s, rate=%.2f ms)\n",
               s_perf_mgr ? "ready" : "unavailable",
               (double)s_target_ns / 1e6,
               s_fn_set_threads ? "yes" : "no",
               (double)s_pref_rate_ns / 1e6);
    }

    auto therm_acq = (fn_therm_acq)dlsym(lib, "AThermal_acquireManager");
    s_fn_therm_stat = (fn_therm_stat)dlsym(lib, "AThermal_getCurrentThermalStatus");
    s_fn_therm_head = (fn_therm_head)dlsym(lib, "AThermal_getThermalHeadroom");
    if (therm_acq) s_therm_mgr = therm_acq();
}

}  // namespace

extern "C" void ps3_android_adpf_register_tid(int32_t tid)
{
    if (tid <= 0) return;
    pthread_mutex_lock(&s_adpf_mu);
    adpf_init_locked();
    if (!s_adpf_enabled || !s_perf_mgr) {
        pthread_mutex_unlock(&s_adpf_mu);
        return;
    }
    for (size_t i = 0; i < s_ntids; i++) {
        if (s_tids[i] == tid) {
            pthread_mutex_unlock(&s_adpf_mu);
            return;
        }
    }
    if (s_ntids < 16) s_tids[s_ntids++] = tid;

    if (!s_perf_sess) {
        s_perf_sess = s_fn_create(s_perf_mgr, s_tids, s_ntids, s_target_ns);
        if (s_perf_sess)
            printf("[adpf] hint session created (%zu thread(s), tid=%d)\n", s_ntids, tid);
    } else if (s_fn_set_threads) {
        if (s_fn_set_threads(s_perf_sess, s_tids, s_ntids) == 0)
            printf("[adpf] hint session updated (%zu threads, +tid=%d)\n", s_ntids, tid);
    } else if (s_fn_close) {
        /* API 33 fallback without setThreads: recreate session with full TID list. */
        s_fn_close(s_perf_sess);
        s_perf_sess = s_fn_create(s_perf_mgr, s_tids, s_ntids, s_target_ns);
    }
    pthread_mutex_unlock(&s_adpf_mu);
}

extern "C" void ps3_android_adpf_report_frame(int64_t actual_ns)
{
    if (actual_ns <= 0) return;
    if (actual_ns < 500000ll) actual_ns = 500000ll;
    if (actual_ns > 250000000ll) actual_ns = 250000000ll;
    pthread_mutex_lock(&s_adpf_mu);
    if (s_perf_sess && s_fn_report) {
        const int64_t now = mono_ns();
        if (s_pref_rate_ns > 0 && s_last_report_ns > 0) {
            const int64_t min_dt = (s_pref_rate_ns * 3) / 4;
            if (now - s_last_report_ns < min_dt) {
                if (actual_ns > s_pending_max_ns) s_pending_max_ns = actual_ns;
                pthread_mutex_unlock(&s_adpf_mu);
                return;
            }
        }
        if (s_pending_max_ns > actual_ns) actual_ns = s_pending_max_ns;
        s_pending_max_ns = 0;
        const int rc = s_fn_report(s_perf_sess, actual_ns);
        if (rc != 0) {
            printf("[adpf] reportActualWorkDuration failed (%d); recreating session\n", rc);
            if (s_fn_close) s_fn_close(s_perf_sess);
            s_perf_sess = (s_perf_mgr && s_fn_create && s_ntids > 0)
                ? s_fn_create(s_perf_mgr, s_tids, s_ntids, s_target_ns) : nullptr;
            s_last_report_ns = 0;
        } else {
            s_last_report_ns = now;
        }
    }
    pthread_mutex_unlock(&s_adpf_mu);
}

extern "C" void ps3_android_pin_role(const char* role, int index)
{
    static int s_on = -1;
    if (s_on < 0) {
        /* Opt-in (PS3_ANDROID_AFFINITY=1): A/B on SM8735P/Android 16 showed
         * hard pinning conflicts with ADPF + EAS dynamic migration (8.5 vs 12.5 fps). */
        const char* e = getenv("PS3_ANDROID_AFFINITY");
        s_on = (e && e[0] == '1') ? 1 : 0;
    }
    if (!s_on) return;
    const long ncpu = sysconf(_SC_NPROCESSORS_CONF);
    if (ncpu < 8) return;
    /* Spread R2's 4 hot threads across distinct big/prime cores on 8-core
     * big.LITTLE / all-big SoCs (e.g. SM8735P: cpu7=Cortex-X4 Prime 3.2 GHz,
     * cpu2..4=high-clock A720, cpu0..1=A720). spurs[3] (spurs 1:0) runs the
     * heaviest serial WWS job list, so give it the Prime core; rsx clock and
     * spurs[2] (spurs 0:2) get dedicated high-clock A720 cores. */
    cpu_set_t set;
    CPU_ZERO(&set);
    int target = -1;
    if (strcmp(role, "rsx") == 0) {
        target = 2;                              /* dedicated high-clock A720 */
    } else if (strcmp(role, "ppu") == 0) {
        CPU_SET(0, &set); CPU_SET(1, &set);      /* off Prime and RSX cores */
        sched_setaffinity(0, sizeof set, &set);
        return;
    } else if (strcmp(role, "spurs") == 0) {
        /* spurs[0..2] = spurs 0:0..0:2, spurs[3] = spurs 1:0 (hottest -> Prime cpu 7). */
        const int prime = (int)(ncpu - 1);
        const int spurs_cores[4] = { 3, 0, 4, prime };
        target = spurs_cores[index & 3];
    }
    if (target >= 0 && target < ncpu) {
        CPU_SET(target, &set);
        if (sched_setaffinity(0, sizeof set, &set) == 0)
            printf("[android] pinned %s[%d] -> cpu %d\n", role, index, target);
    }
}

extern "C" int ps3_android_thermal_status(void)
{
    pthread_mutex_lock(&s_adpf_mu);
    adpf_init_locked();
    int st = -1;
    if (s_therm_mgr && s_fn_therm_stat)
        st = s_fn_therm_stat(s_therm_mgr);
    pthread_mutex_unlock(&s_adpf_mu);
    return st;
}

void res_android_setup(int* argc, char*** argv)
{
    const char* internal = SDL_AndroidGetInternalStoragePath();
    s_root = internal ? internal : "/data/local/tmp/resistance2";
    if (const char* r = getenv("RES_ROOT"); r && *r) s_root = r;
    mkdirs(s_root);
    log_start();
    printf("[android] Resistance 2 root %s\n", s_root.c_str());

    read_env_file();

    const std::string r = s_root;
    mkdirs(r + "/disc");
    mkdirs(r + "/elf");
    mkdirs(r + "/dev_hdd0/home/00000001/savedata");
    mkdirs(r + "/dev_hdd1");
    mkdirs(r + "/cache/spirv");
    mkdirs(r + "/cache/pipeguard");
    mkdirs(r + "/mods");

    setenv("RES_ROOT", r.c_str(), 1);
    set_default("PS3_VFS_ROOT", r + "/disc");
    set_default("PS3_HDD0_ROOT", r + "/dev_hdd0");
    set_default("PS3_HDD1_ROOT", r + "/dev_hdd1");
    set_default("PS3_GAMEDATA_ROOT", r);
    set_default("PS3RECOMP_SPIRV_CACHE", r + "/cache/spirv");
    /* Adreno's shader compiler can crash in vkCreateGraphicsPipelines: the
     * pair that killed a run is skipped on the next one (rsx_vulkan_backend.c). */
    set_default("PS3RECOMP_VK_PIPE_GUARD", r + "/cache/pipeguard");
    set_default("PS3RECOMP_VK_PIPELINE_CACHE", r + "/cache/vk_pipelines.bin");
    set_default("PS3_MODS_DIR", r + "/mods");
    /* FFmpeg ships in the APK as libavcodec.so / libavutil.so (android/package_apk.sh). */
    set_default("PS3RECOMP_FFMPEG_AVCODEC", "libavcodec.so");
    set_default("PS3RECOMP_FFMPEG_AVUTIL", "libavutil.so");
    set_default("PS3_TITLE", "Resistance 2");
    set_default("PS3_VERBOSE", "0");
    /* Vulkan windowed backend with guest shaders, batched draws, render-pass
     * merging (narrow passes) + deferred clears + 1200p swapchain cap for fast
     * mobile presents (Adreno/Mali TBDR best practices). */
    set_default("PS3RECOMP_VK_WINDOW", "1");
    set_default("PS3RECOMP_FULLSCREEN", "1");
    set_default("PS3RECOMP_VK_GUEST_PROGRAMS", "1");
    set_default("VK_DYNAMIC_RENDERING", "1");
    set_default("VK_DRAW_BATCH", "1");
    set_default("VK_DRAW_BATCH_MAX", "4096");
    /* The 2x1 antialiased scene at pixel width (1280x704, not 2560x704): half
     * the fill, and no 2560-wide targets for the Adreno GMEM workarounds to
     * slow down (12 -> 18 fps on the Adreno 825 test tablet). The engine reads
     * the narrower target where the game asks for the sample-wide one, so fog,
     * smoke and grading are the same as with AA. PS3RECOMP_NO_2X_AA=0 in
     * env.txt brings the full AA back. */
    set_default("PS3RECOMP_NO_2X_AA", "1");
    set_default("PS3_ADPF_TARGET_MS", "33.33");
    set_default("PS3RECOMP_VK_SWAPCHAIN_MAX_H", "1200");
    set_default("PS3_RES_SCALE", "0.6");
    set_default("PS3_ANISO", "8");
    /* Small passes get depth targets sized to their own clip (~2 GB less GPU RAM). */
    set_default("PS3RECOMP_ENG_ZETA_FIT", "1");
    /* Prevent WWS job manager stale descriptor hang on mobile thread scheduling. */
    set_default("SPU_WWS_DESC_REFRESH", "1");
    /* Prevent 7.1 -> stereo downmix clipping/distortion on loud explosions. */
    set_default("PS3_AUDIO_LIMITER", "1");
    /* No keyboard on a tablet/phone: SDL controllers only. */
    set_default("PAD_NO_KEYBOARD", "1");
    /* Telemetry & FPS logging for device profiling (disable in env.txt if undesired). */
    set_default("PS3_TELEMETRY", "1");
    set_default("PS3RECOMP_VK_FPS", "1");

    /* Qualcomm Adreno Turbo: keep GPU clocks awake during active gameplay
     * (PS3_ADRENO_TURBO=0 disables; released on backgrounding and exit). */
    {
        const char* te = getenv("PS3_ADRENO_TURBO");
        s_turbo_wanted = !(te && te[0] == '0');
        if (s_turbo_wanted) {
            std::atexit(adreno_atexit_off);
            adreno_apply_turbo(true);
        }
        SDL_AddEventWatch(android_lifecycle_watch, nullptr);
    }

    SDL_SetHint(SDL_HINT_ORIENTATIONS, "LandscapeLeft LandscapeRight");
    SDL_SetHint(SDL_HINT_ANDROID_TRAP_BACK_BUTTON, "1");
    SDL_SetHint(SDL_HINT_ACCELEROMETER_AS_JOYSTICK, "0");

    static std::string elf = r + "/elf/EBOOT.elf";
    if (const char* e = getenv("RES_ELF"); e && *e) elf = e;
    if (!exists(elf))
        fprintf(stderr, "[android] %s is missing: push the game with android/push_data.sh\n", elf.c_str());
    static char arg0[] = "ResistanceRecomp";
    static char* av[3] = { arg0, (char*)elf.c_str(), nullptr };
    *argc = 2;
    *argv = av;
}

#endif /* __ANDROID__ */

