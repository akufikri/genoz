#include <IOKit/IOService.h>
#include <IOKit/IOLib.h>
#include <mach/kmod.h>

class GenozAegis : public IOService {
    OSDeclareDefaultStructors(GenozAegis)
    typedef IOService super;
public:
    virtual bool start(IOService *provider) override;
    virtual void stop(IOService *provider) override;
};

OSDefineMetaClassAndStructors(GenozAegis, IOService)

bool GenozAegis::start(IOService *provider) {
    if (!super::start(provider)) return false;
    setProperty("genoz_version", "0.1.0");
    IOLog("genoz.aegis: loaded\n");
    registerService();
    return true;
}

void GenozAegis::stop(IOService *provider) {
    IOLog("genoz.aegis: unloaded\n");
    super::stop(provider);
}

static kern_return_t genoz_kmod_start(kmod_info_t *ki, void *data) {
    (void)ki;
    (void)data;
    return KERN_SUCCESS;
}

static kern_return_t genoz_kmod_stop(kmod_info_t *ki, void *data) {
    (void)ki;
    (void)data;
    return KERN_SUCCESS;
}

KMOD_EXPLICIT_DECL(com.genoz.aegis, "0.1.0", genoz_kmod_start, genoz_kmod_stop)
