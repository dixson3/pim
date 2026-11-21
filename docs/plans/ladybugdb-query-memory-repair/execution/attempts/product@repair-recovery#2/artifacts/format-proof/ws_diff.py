import sys,difflib,re
a=re.sub(r'\s','',open(sys.argv[1]).read()); b=re.sub(r'\s','',open(sys.argv[2]).read())
for op,i1,i2,j1,j2 in difflib.SequenceMatcher(None,a,b,autojunk=False).get_opcodes():
    if op!='equal': print(op, repr(a[max(0,i1-40):i2+20]), '->', repr(b[max(0,j1-40):j2+20]))
