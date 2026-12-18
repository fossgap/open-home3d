// Pixel feedback latency for the 1920x1080 stress fixture. Run with
// scripts/test-latency.sh, which always provides an isolated X server.
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/extensions/XTest.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

static double milliseconds(void) {
    struct timespec when;
    clock_gettime(CLOCK_MONOTONIC, &when);
    return when.tv_sec * 1.e3 + when.tv_nsec * 1.e-6;
}

static int marker(Display *d, Window w, int x, int y) {
    XImage *image = XGetImage(d, w, x-10, y-3, 20, 7, AllPlanes, ZPixmap);
    if (!image) return 0;
    int count = 0;
    for (int i = 0; i < 20; ++i) {
        for (int j = 0; j < 7; ++j) {
            unsigned long pixel = XGetPixel(image, i, j);
            int blue = pixel & 0xff, red = (pixel >> 16) & 0xff;
            count += (blue > 155 && blue - red > 106);
        }
    }
    XDestroyImage(image);
    return count > 15;
}

static int compare(const void *pa, const void *pb) {
    double a = *(const double *)pa, b = *(const double *)pb;
    return (a > b) - (a < b);
}

int main(int argc, char **argv) {
    if (argc != 3 || !getenv("OH3D_ISOLATED_X11")) return 2;
    Display *d = XOpenDisplay(NULL);
    if (!d) return 3;
    Window w = strtoul(argv[1], NULL, 0);
    int size = atoi(argv[2]), cols = ceil(sqrt(size));
    double width = cols * 1900.0 + 2000, height = ceil((double)size/cols) * 1800 + 2000;
    double pane = round((1920-258)*.494) - 2;
    double k = fmin((pane-114)/width,(1080-147-34-112)/height);
    int top = lround((147+1080-34-height*k)*.5);
    int center = (int)(258 + pane*.5), pointer = center - 120;
    XTestFakeMotionEvent(d, -1, pointer, top, 0);
    XSync(d, False);
    usleep(300000);
    XTestFakeButtonEvent(d, 1, True, 0);
    XSync(d, False);
    usleep(200000);
    enum { SAMPLES = 40 };
    double times[SAMPLES];
    int success = 1;
    for (int i = -4; i < SAMPLES; ++i) {
        int y = top - (i % 2 ? 48 : 17);
        if (marker(d,w,center+90,y)) {success = 0;break;}
        double start = milliseconds();
        XTestFakeMotionEvent(d, -1, pointer, y, 0);
        XFlush(d);
        while (!marker(d,w,center+90,y)) {
            usleep(1000);
            if (milliseconds()-start > 3000) {
                fprintf(stderr, "No selected wall at %d, %d (sample %d)\n", center+90,y,i);
                success = 0;
                break;
            }
        }
        if (!success) break;
        if (i >= 0) times[i] = milliseconds()-start;
    }
    XTestFakeButtonEvent(d, 1, False, 0);
    XSync(d, False);
    XCloseDisplay(d);
    if (!success) return 4;
    qsort(times, SAMPLES, sizeof(double), compare);
    printf("{\"items\":%d,\"samples\":%d,\"p50_ms\":%.2f,\"p95_ms\":%.2f,\"max_ms\":%.2f}\n",
        size,SAMPLES,times[19],times[37],times[39]);
    return 0;
}
