/*
 * Atrapa usługi Windows „GalaxyCommunication” dla prefiksów Wine/Protona OpenGalaxy.
 *
 * Galaxy.dll w grach (SDK GOG Galaxy) przed połączeniem z 127.0.0.1:9977 uruchamia usługę
 * GalaxyCommunication przez menedżera usług; bez niej Init kończy się błędem
 * „GalaxyRuntimeError - Could not start GalaxyService” (nagrane na Prison Architect).
 * Prawdziwą usługę zastępuje `og` nasłuchujący na porcie 9977 po stronie Linuksa,
 * więc ta atrapa tylko zgłasza stan RUNNING i czeka na zatrzymanie.
 *
 * Budowanie: i686-w64-mingw32-gcc -O2 -s -o GalaxyCommunication.exe GalaxyCommunication.c -ladvapi32
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#include <windows.h>
#include <stdio.h>

/* krótki dziennik obok pliku .exe (GalaxyCommunication.log) – do diagnozy w prefiksach */
static FILE *dziennik;
static void zapisz(const char *t)
{
    if (dziennik) { fprintf(dziennik, "%lu %s\n", (unsigned long)GetTickCount(), t); fflush(dziennik); }
}

static SERVICE_STATUS_HANDLE uchwyt;
static SERVICE_STATUS stan;
static HANDLE stop;

static DWORD WINAPI sterowanie(DWORD kod, DWORD typ, LPVOID dane, LPVOID kontekst)
{
    (void)typ; (void)dane; (void)kontekst;
    switch (kod) {
    case SERVICE_CONTROL_STOP:
    case SERVICE_CONTROL_SHUTDOWN:
        zapisz("zatrzymanie");
        stan.dwCurrentState = SERVICE_STOP_PENDING;
        SetServiceStatus(uchwyt, &stan);
        SetEvent(stop);
        return NO_ERROR;
    case SERVICE_CONTROL_INTERROGATE:
        SetServiceStatus(uchwyt, &stan);
        return NO_ERROR;
    default:
        return ERROR_CALL_NOT_IMPLEMENTED;
    }
}

static void WINAPI usluga(DWORD argc, LPSTR *argv)
{
    (void)argc; (void)argv;
    uchwyt = RegisterServiceCtrlHandlerExA("GalaxyCommunication", sterowanie, NULL);
    if (!uchwyt) {
        zapisz("RegisterServiceCtrlHandlerEx nieudane");
        return;
    }
    stop = CreateEventA(NULL, TRUE, FALSE, NULL);
    stan.dwServiceType = SERVICE_WIN32_OWN_PROCESS;
    stan.dwControlsAccepted = SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN;
    stan.dwCurrentState = SERVICE_RUNNING;
    SetServiceStatus(uchwyt, &stan);
    zapisz("RUNNING");
    WaitForSingleObject(stop, INFINITE);
    stan.dwCurrentState = SERVICE_STOPPED;
    SetServiceStatus(uchwyt, &stan);
}

int main(void)
{
    char sciezka[MAX_PATH];
    DWORD n = GetModuleFileNameA(NULL, sciezka, MAX_PATH);
    if (n > 4 && n < MAX_PATH) {
        strcpy(sciezka + n - 4, ".log");
        dziennik = fopen(sciezka, "a");
    }
    zapisz("start");
    SERVICE_TABLE_ENTRYA tablica[] = { { (LPSTR)"GalaxyCommunication", usluga }, { NULL, NULL } };
    BOOL ok = StartServiceCtrlDispatcherA(tablica);
    zapisz(ok ? "koniec" : "StartServiceCtrlDispatcher nieudane");
    return ok ? 0 : 1;
}
