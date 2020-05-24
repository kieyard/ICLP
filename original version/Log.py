#imports necassary scripts
import tkinter as tk
import ICLP
import DragAndDropFrames as DnDF 

#cretes frame for log
def CreateLogFrame(root):
	LogFrame = DnDF.DnDFrame(root, bg = "grey", highlightbackground = "black", highlightthickness=5)
	LogFrame.place(relx = 0.1, rely = 0.9, relwidth = 0.9, relheight = 0.1)	

	dimmensionFrame = tk.Frame(root, bg = "grey")
	dimmensionFrame.place(relx = 0.1, rely = 0.88, relwidth = 0.9, relheight = 0.02)	

	global dimmensions
	dimmensions = tk.Label(dimmensionFrame, bg = "grey", justify = tk.LEFT, anchor = "w")
	dimmensions.place(relx = 0, rely = 0, relwidth = 1, relheight = 1)


	global Log 
	Log = tk.Label(LogFrame, justify = tk.LEFT, anchor = "w")
	Log.place(relx = 0, rely = 0, relwidth = 1, relheight = 1)
	global LogOutput 
	LogOutput = ["Log Created \n"]

#prints passed in entry to log
def OutputToLog(LogEntry):
	if (len(LogOutput) >= 5):
		del LogOutput[0]
		LogOutput.append(LogEntry + "\n")
	else:
		LogOutput.append(LogEntry + "\n")

	LogText = ""
	for i in range(len(LogOutput)):
		LogText = LogText + LogOutput[i]

	Log["text"] = LogText

def OutputToDimmensions(name,x,y,w,h):
	dimmensionText = ("rectangle " + str(name) + " is at (" + str(x) + "," + str(y) + ") and has dimmensions " + str(abs(w)) + " x " + str(abs(h)))
	dimmensions["text"] = dimmensionText

