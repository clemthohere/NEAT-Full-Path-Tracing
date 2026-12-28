// What the software card of GitHub's computers can do.
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <cstdio>
#include <initializer_list>
#pragma comment(lib, "d3d12.lib")
#pragma comment(lib, "dxgi.lib")
#ifdef AGILITY
extern "C" { __declspec(dllexport) extern const UINT D3D12SDKVersion = AGILITY; }
extern "C" { __declspec(dllexport) extern const char* D3D12SDKPath = ".\\D3D12\\"; }
#endif
template <class T> bool ask(ID3D12Device* d, D3D12_FEATURE f, T& t) { return SUCCEEDED(d->CheckFeatureSupport(f, &t, sizeof t)); }
int main()
{
    IDXGIFactory4* factory = nullptr; CreateDXGIFactory2(0, IID_PPV_ARGS(&factory));
    IDXGIAdapter1* a = nullptr;
    for (UINT i = 0; factory->EnumAdapters1(i, &a) == S_OK; i++) { DXGI_ADAPTER_DESC1 s; a->GetDesc1(&s); printf("adapter %u: %ls, flags %u, %llu MiB shared\n", i, s.Description, s.Flags, s.SharedSystemMemory >> 20); a->Release(); }
    HRESULT hr = factory->EnumWarpAdapter(IID_PPV_ARGS(&a));
    ID3D12Device* d = nullptr;
    hr = D3D12CreateDevice(a, D3D_FEATURE_LEVEL_12_1, IID_PPV_ARGS(&d));
    printf("device %08lx\n", hr); if (FAILED(hr)) return 1;
    char path[MAX_PATH] = ""; if (HMODULE m = GetModuleHandleA("d3d10warp.dll")) GetModuleFileNameA(m, path, MAX_PATH); printf("warp %s\n", path);
    path[0] = 0; if (HMODULE m = GetModuleHandleA("D3D12Core.dll")) GetModuleFileNameA(m, path, MAX_PATH); printf("core %s\n", path);
    for (int m : {0x69, 0x68, 0x67, 0x66, 0x65}) { D3D12_FEATURE_DATA_SHADER_MODEL s = {(D3D_SHADER_MODEL)m}; if (ask(d, D3D12_FEATURE_SHADER_MODEL, s)) { printf("shader model %x\n", s.HighestShaderModel); break; } }
    D3D12_FEATURE_DATA_D3D12_OPTIONS o0 = {}; ask(d, D3D12_FEATURE_D3D12_OPTIONS, o0); printf("binding tier %d, typed loads %d\n", o0.ResourceBindingTier, o0.TypedUAVLoadAdditionalFormats);
    D3D12_FEATURE_DATA_D3D12_OPTIONS1 o1 = {}; ask(d, D3D12_FEATURE_D3D12_OPTIONS1, o1); printf("waves %d, lanes %u to %u, int64 %d\n", o1.WaveOps, o1.WaveLaneCountMin, o1.WaveLaneCountMax, o1.Int64ShaderOps);
    D3D12_FEATURE_DATA_D3D12_OPTIONS4 o4 = {}; ask(d, D3D12_FEATURE_D3D12_OPTIONS4, o4); printf("16 bit %d\n", o4.Native16BitShaderOpsSupported);
    D3D12_FEATURE_DATA_D3D12_OPTIONS5 o5 = {}; ask(d, D3D12_FEATURE_D3D12_OPTIONS5, o5); printf("raytracing tier %d\n", o5.RaytracingTier);
    D3D12_FEATURE_DATA_D3D12_OPTIONS12 o12 = {}; ask(d, D3D12_FEATURE_D3D12_OPTIONS12, o12); printf("enhanced barriers %d\n", o12.EnhancedBarriersSupported);
    SYSTEM_INFO si; GetSystemInfo(&si); MEMORYSTATUSEX ms = {sizeof ms}; GlobalMemoryStatusEx(&ms); printf("%lu processors, %llu MiB\n", si.dwNumberOfProcessors, ms.ullTotalPhys >> 20);
}
