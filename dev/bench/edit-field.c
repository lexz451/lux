// A Windows program for dev/bench/x11-paste.py: one text field, whose text is written to a
// file at every change.
#include <stdio.h>
#include <windows.h>

static HWND field;
static char path[MAX_PATH];

static LRESULT CALLBACK handle(HWND window, UINT message, WPARAM wide, LPARAM param)
{
    if ((message == WM_COMMAND) && (HIWORD(wide) == EN_CHANGE))
    {
        WCHAR text[1024];
        char utf8[4096];
        GetWindowTextW(field, text, 1024);
        WideCharToMultiByte(CP_UTF8, 0, text, -1, utf8, sizeof(utf8), NULL, NULL);
        FILE *file = fopen(path, "wb");
        if (file)
        {
            fputs(utf8, file);
            fclose(file);
        }
    }

    if (message == WM_SETFOCUS)
    {
        SetFocus(field);
    }

    if (message == WM_DESTROY)
    {
        PostQuitMessage(0);
    }

    return DefWindowProcW(window, message, wide, param);
}

int main(int argc, char **argv)
{
    if (argc != 2)
    {
        return 2;
    }

    snprintf(path, sizeof(path), "%s", argv[1]);
    WNDCLASSW kind = {.lpfnWndProc = handle, .lpszClassName = L"edit-field", .hInstance = GetModuleHandleW(NULL)};
    RegisterClassW(&kind);
    HWND window = CreateWindowW(L"edit-field", L"edit-field", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 200, 200, 600, 300,
        NULL, NULL, kind.hInstance, NULL);
    field = CreateWindowW(L"EDIT", L"", WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL, 10, 10, 560, 40,
        window, NULL, kind.hInstance, NULL);
    SetFocus(field);
    MSG message;
    while (GetMessageW(&message, NULL, 0, 0) > 0)
    {
        TranslateMessage(&message);
        DispatchMessageW(&message);
    }
    return 0;
}
