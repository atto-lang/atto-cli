"""Independent actual-filesystem reference, not execution of the Rust CLI."""
import tempfile, pathlib, os, itertools, concurrent.futures
checked=0
with tempfile.TemporaryDirectory() as d:
 p=pathlib.Path(d)
 for a,b,existing in itertools.product([b'',b'a',b'b'*4096],repeat=3):
  for present in (False,True):
   out=p/'out'; s1=p/'s1'; s2=p/'s2'
   for x in (out,s1,s2):x.unlink(missing_ok=True)
   if present:out.write_bytes(existing)
   s1.write_bytes(a);s2.write_bytes(b)
   def link(s):
    try:os.link(s,out);return True
    except FileExistsError:return False
   with concurrent.futures.ThreadPoolExecutor(max_workers=2) as e:
    successes=list(e.map(link,[s1,s2]))
   assert sum(successes)==(0 if present else 1)
   assert out.read_bytes()==(existing if present else (a if successes[0] else b))
   s1.unlink();s2.unlink();assert out.exists()
   checked+=1
 print(f'{checked}/{checked} actual filesystem no-clobber cases passed')
