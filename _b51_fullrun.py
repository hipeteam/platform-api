import faulthandler, sys, pytest
faulthandler.dump_traceback_later(1500, exit=True)
sys.exit(pytest.main(["-q","-p","no:cacheprovider","tests","-ra","--tb=short"]))
