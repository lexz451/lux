// A Windows program with a tray icon, for dev/bench/x11-tray.py. It writes what happens to the
// file it's given: the clicks, where its menu opened and what was picked there.
#include <stdio.h>
#include <windows.h>
#include <shellapi.h>

#define FROM_ICON (WM_APP + 1)

static FILE *output;

static LRESULT CALLBACK handle(HWND window, UINT message, WPARAM wparam, LPARAM lparam)
{
    if (message == FROM_ICON && lparam == WM_LBUTTONUP)
    {
        fprintf(output, "left\n");
    } else if (message == FROM_ICON && lparam == WM_RBUTTONUP)
    {
        POINT at;
        GetCursorPos(&at);
        fprintf(output, "right %ld %ld\n", at.x, at.y);
        fflush(output);
        HMENU menu = CreatePopupMenu();
        AppendMenuA(menu, MF_STRING, 1, "Show the window");
        AppendMenuA(menu, MF_STRING, 2, "Settings");
        AppendMenuA(menu, MF_SEPARATOR, 0, NULL);
        AppendMenuA(menu, MF_STRING, 3, "Quit");
        SetForegroundWindow(window);
        int picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, window, NULL);
        fprintf(output, "picked %d\n", picked);
        DestroyMenu(menu);
    } else
    {
        return DefWindowProcA(window, message, wparam, lparam);
    }

    fflush(output);
    return 0;
}

int main(int count, char **arguments)
{
    output = count > 1 ? fopen(arguments[1], "w") : NULL;
    if (!output)
    {
        return 1;
    }

    WNDCLASSA kind = {.lpfnWndProc = handle, .hInstance = GetModuleHandle(NULL), .lpszClassName = "tray-icon"};
    RegisterClassA(&kind);
    HWND window = CreateWindowA("tray-icon", "Tray", WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, NULL, NULL, kind.hInstance, NULL);
    NOTIFYICONDATAA icon = {.cbSize = sizeof(icon), .hWnd = window, .uID = 1, .uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP,
        .uCallbackMessage = FROM_ICON, .hIcon = LoadIcon(NULL, IDI_INFORMATION), .szTip = "A Windows program"};
    fprintf(output, "added %d\n", Shell_NotifyIconA(NIM_ADD, &icon));
    fflush(output);
    MSG message;
    while (GetMessage(&message, NULL, 0, 0) > 0)
    {
        TranslateMessage(&message);
        DispatchMessage(&message);
    }

    return 0;
}
